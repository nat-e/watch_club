//! The Screens that talk to a real server: a TV that WatchClub's receiver page runs on, and a Player in
//! a browser. A WebSocket needs a connection of its own.

use std::{net::Ipv4Addr, time::Duration};

use axum::http::{HeaderValue, StatusCode, header::COOKIE};
use futures_util::{SinkExt as _, StreamExt as _};
use serde_json::Value;
use tokio::{
    net::{TcpListener, TcpStream},
    time,
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream,
    tungstenite::{self, Message, client::IntoClientRequest as _},
};
use watch_club::AppContext;

/// The time a test waits for a message before it gives up
const MESSAGE_TIMEOUT: Duration = Duration::from_secs(10);

/// A server that Screens connect to, until the test ends.
pub struct ScreenServer {
    address: String,
}

/// A connected Screen.
pub struct FakeScreen {
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
}

impl ScreenServer {
    /// Serves the app with this context, which the test's `Client` shares.
    pub async fn start(context: AppContext) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let address = listener.local_addr().unwrap().to_string();
        tokio::spawn(async move {
            axum::serve(listener, watch_club::router(context))
                .await
                .unwrap();
        });
        Self { address }
    }

    /// Connects a TV with the token it got from the app that cast.
    pub async fn connect_tv(&self, token: &str) -> FakeScreen {
        let url = format!("ws://{}/api/tv?token={token}", self.address);
        let (socket, _) = tokio_tungstenite::connect_async(url).await.unwrap();
        FakeScreen { socket }
    }

    /// Connects the Player with this ID, from the browser that has this session cookie.
    pub async fn connect_player(&self, screen_id: &str, session_cookie: &str) -> FakeScreen {
        self.connect_player_from("same-origin", screen_id, session_cookie)
            .await
            .unwrap()
    }

    /// Connects the Player as `connect_player` does, from a page that the browser says is on this site,
    /// such as `same-site`. Returns the status of a refusal.
    pub async fn connect_player_from(
        &self,
        site: &'static str,
        screen_id: &str,
        session_cookie: &str,
    ) -> Result<FakeScreen, StatusCode> {
        let url = format!("ws://{}/api/player?screen_id={screen_id}", self.address);
        let mut request = url.into_client_request().unwrap();
        let cookie = HeaderValue::from_str(&format!("session={session_cookie}")).unwrap();
        request.headers_mut().insert(COOKIE, cookie);
        request
            .headers_mut()
            .insert("sec-fetch-site", HeaderValue::from_static(site));
        match tokio_tungstenite::connect_async(request).await {
            Ok((socket, _)) => Ok(FakeScreen { socket }),
            Err(tungstenite::Error::Http(refusal)) => Err(refusal.status()),
            Err(error) => panic!("the Player couldn't connect: {error}"),
        }
    }
}

impl FakeScreen {
    /// Returns the next message, or None once the server closed the socket. Panics when nothing
    /// comes, rather than let the test hang.
    pub async fn next_message(&mut self) -> Option<Value> {
        let frame = time::timeout(MESSAGE_TIMEOUT, self.socket.next())
            .await
            .expect("the server said nothing");
        match frame {
            Some(Ok(Message::Text(text))) => Some(serde_json::from_str(&text).unwrap()),
            // It drops the connection rather than say goodbye
            Some(Ok(Message::Close(_)) | Err(_)) | None => None,
            Some(Ok(other)) => panic!("the server sent {other:?}"),
        }
    }

    pub async fn report(&mut self, report: Value) {
        self.socket
            .send(Message::Text(report.to_string().into()))
            .await
            .unwrap();
    }
}
