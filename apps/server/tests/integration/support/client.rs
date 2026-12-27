//! A client for the API's tests, which sends requests to the app's router without a server.

use std::{collections::BTreeMap, time::Duration};

use axum::{
    Router,
    body::Body,
    http::{
        HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode,
        header::{AUTHORIZATION, CONTENT_TYPE, COOKIE, SET_COOKIE},
    },
};
use axum_extra::extract::cookie::Cookie;
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;
use watch_club::{
    AppContext, AppsSentry,
    db::Pool,
    domain::{accounts::users::CurrentUser, contents::metadata::MetadataProviders},
};

use super::{PASSWORD, app_context};

/// A browser or app calling the API. Like a browser, it keeps the cookies the API sets; like an
/// app, it can send a session token instead. A clone sends the same cookies and token, as if
/// someone copied them.
#[derive(Clone)]
pub struct Client {
    router: Router,
    cookies: BTreeMap<String, String>,
    headers: HeaderMap,
}

/// The time a test waits for an event of an open stream before it gives up
const EVENT_TIMEOUT: Duration = Duration::from_secs(5);

/// The API's answer to a request.
#[derive(Debug)]
pub struct Response {
    pub status: StatusCode,
    pub headers: HeaderMap,
    /// The JSON body, or `Null` when there's none
    pub body: Value,
    /// The body as it came, which the files of a stream answer with
    pub bytes: Vec<u8>,
}

impl Client {
    /// Calls an app whose calls to the Metadata Providers fail, as nothing answers them.
    pub async fn new(db: &Pool) -> Self {
        Self::with_context(app_context(db).await)
    }

    /// Calls an app that calls these Metadata Providers, such as a `FakeTmdb`'s.
    pub async fn with_metadata_providers(db: &Pool, metadata_providers: MetadataProviders) -> Self {
        Self::with_context(AppContext {
            metadata_providers,
            ..app_context(db).await
        })
    }

    /// Calls an app whose host set these Sentry settings for the apps.
    pub async fn with_apps_sentry(db: &Pool, apps_sentry: AppsSentry) -> Self {
        Self::with_context(AppContext {
            apps_sentry,
            ..app_context(db).await
        })
    }

    /// Calls an app that runs with this context, such as one whose changes a test watches.
    pub fn with_context(context: AppContext) -> Self {
        Self {
            router: watch_club::router(context),
            cookies: BTreeMap::new(),
            headers: HeaderMap::new(),
        }
    }

    /// Sends this header with every request, as a reverse proxy in front of the server would.
    pub fn set_header(&mut self, name: &'static str, value: &'static str) {
        self.headers.insert(name, HeaderValue::from_static(value));
    }

    pub async fn get(&mut self, uri: &str) -> Response {
        self.send(Method::GET, uri, None).await
    }

    /// Gets the URI with these headers too, such as a `Range`.
    pub async fn get_with_headers(
        &mut self,
        uri: &str,
        headers: &[(HeaderName, &str)],
    ) -> Response {
        self.send_with_headers(Method::GET, uri, headers).await
    }

    /// Sends a request without a body, with these headers too.
    pub async fn send_with_headers(
        &mut self,
        method: Method,
        uri: &str,
        headers: &[(HeaderName, &str)],
    ) -> Response {
        let mut request = self.build_request(method, uri, None);
        for (name, value) in headers {
            let value = HeaderValue::from_str(value).unwrap();
            request.headers_mut().insert(name, value);
        }
        self.send_request(request).await
    }

    pub async fn head(&mut self, uri: &str) -> Response {
        self.send(Method::HEAD, uri, None).await
    }

    pub async fn post(&mut self, uri: &str, body: Value) -> Response {
        self.send(Method::POST, uri, Some(body)).await
    }

    pub async fn post_without_body(&mut self, uri: &str) -> Response {
        self.send(Method::POST, uri, None).await
    }

    pub async fn put(&mut self, uri: &str, body: Value) -> Response {
        self.send(Method::PUT, uri, Some(body)).await
    }

    /// Sends the request as the Screen with this token would, which has no cookie.
    pub async fn put_as_screen(&mut self, uri: &str, screen_token: &str, body: Value) -> Response {
        let mut screen = Self {
            router: self.router.clone(),
            cookies: BTreeMap::new(),
            headers: HeaderMap::new(),
        };
        screen.set_bearer_token(screen_token);
        screen.put(uri, body).await
    }

    /// Sends these bytes as they are, such as an image.
    pub async fn put_bytes(&mut self, uri: &str, bytes: Vec<u8>) -> Response {
        let mut request = self.build_request(Method::PUT, uri, None);
        let content_type = HeaderValue::from_static("application/octet-stream");
        request.headers_mut().insert(CONTENT_TYPE, content_type);
        *request.body_mut() = Body::from(bytes);
        self.send_request(request).await
    }

    pub async fn patch(&mut self, uri: &str, body: Value) -> Response {
        self.send(Method::PATCH, uri, Some(body)).await
    }

    pub async fn delete(&mut self, uri: &str) -> Response {
        self.send(Method::DELETE, uri, None).await
    }

    /// Signs the User in with `PASSWORD`, as the web app does.
    pub async fn sign_in(&mut self, user: &CurrentUser) {
        let credentials = serde_json::json!({ "username": user.username, "password": PASSWORD });
        let response = self.post("/api/auth/login", credentials).await;
        assert_eq!(response.status, StatusCode::OK, "{response:?}");
    }

    /// Signs the User in with `PASSWORD`, as the mobile apps do, and sends the token from then on.
    pub async fn sign_in_app(&mut self, user: &CurrentUser) {
        let credentials = serde_json::json!({ "username": user.username, "password": PASSWORD });
        let response = self.post("/api/auth/login/token", credentials).await;
        assert_eq!(response.status, StatusCode::CREATED, "{response:?}");
        let token = response.body["token"].as_str().unwrap();
        self.set_bearer_token(token);
    }

    /// Sends this token in the `Authorization` header of every request.
    pub fn set_bearer_token(&mut self, token: &str) {
        let authorization = HeaderValue::from_str(&format!("Bearer {token}")).unwrap();
        self.headers.insert(AUTHORIZATION, authorization);
    }

    /// Opens a stream the API keeps open, such as the changes stream, whose events the test reads
    /// one by one. Unlike the other requests, it doesn't wait for the body.
    pub async fn open_stream(&self, uri: &str) -> EventStream {
        let request = self.build_request(Method::GET, uri, None);
        let response = self.router.clone().oneshot(request).await.unwrap();
        EventStream {
            status: response.status(),
            headers: response.headers().clone(),
            body: response.into_body(),
            unread: String::new(),
        }
    }

    async fn send(&mut self, method: Method, uri: &str, body: Option<Value>) -> Response {
        self.send_request(self.build_request(method, uri, body))
            .await
    }

    async fn send_request(&mut self, request: Request<Body>) -> Response {
        let response = self.router.clone().oneshot(request).await.unwrap();

        for header in response.headers().get_all(SET_COOKIE) {
            let cookie = Cookie::parse(header.to_str().unwrap()).unwrap();
            // The API removes a cookie by setting it again with no time left
            if cookie.max_age() == Some(time::Duration::ZERO) {
                self.cookies.remove(cookie.name());
            } else {
                self.cookies
                    .insert(cookie.name().to_owned(), cookie.value().to_owned());
            }
        }
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes)
                .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()))
        };
        Response {
            status,
            headers,
            body,
            bytes: bytes.to_vec(),
        }
    }

    /// Returns the request to send, with the client's headers and cookies.
    fn build_request(&self, method: Method, uri: &str, body: Option<Value>) -> Request<Body> {
        let mut request = Request::builder().method(method).uri(uri);
        for (name, value) in &self.headers {
            request = request.header(name, value);
        }
        if !self.cookies.is_empty() {
            let cookies: Vec<_> = self
                .cookies
                .iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect();
            request = request.header(COOKIE, cookies.join("; "));
        }
        let body = match body {
            Some(json) => {
                request = request.header(CONTENT_TYPE, "application/json");
                Body::from(json.to_string())
            }
            None => Body::empty(),
        };
        request.body(body).unwrap()
    }
}

/// A stream of Server-Sent Events the API keeps open, with the response that opened it.
pub struct EventStream {
    pub status: StatusCode,
    pub headers: HeaderMap,
    body: Body,
    /// What came in after the last event read
    unread: String,
}

impl EventStream {
    /// Returns the next event, as its lines, or None once the stream ends. Panics when nothing
    /// comes within `EVENT_TIMEOUT`, rather than let the test hang.
    pub async fn next_event(&mut self) -> Option<String> {
        loop {
            if let Some(event) = self.take_event() {
                return Some(event);
            }

            let frame = tokio::time::timeout(EVENT_TIMEOUT, self.body.frame())
                .await
                .expect("the stream sent nothing");
            let frame = frame?.unwrap();
            let data = frame.into_data().expect("a stream only sends data");
            self.unread.push_str(str::from_utf8(&data).unwrap());
        }
    }

    /// Takes the first whole event out of what came in, if there's one.
    fn take_event(&mut self) -> Option<String> {
        let end = self.unread.find("\n\n")?;
        let event = self.unread[..end].to_owned();
        self.unread.drain(..end + 2);
        Some(event)
    }
}
