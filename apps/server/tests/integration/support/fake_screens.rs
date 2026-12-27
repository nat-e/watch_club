//! Screens that talk to a real server, such as a Player or a Chromecast: a WebSocket needs a connection
//! of its own.

use std::{net::Ipv4Addr, time::Duration};

use axum::http::StatusCode;
use futures_util::{SinkExt as _, StreamExt as _};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::{
    net::{TcpListener, TcpStream},
    time,
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream,
    tungstenite::{self, Message},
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

    /// Connects the Screen with this token.
    pub async fn connect(&self, screen_token: &str) -> FakeScreen {
        self.try_connect(screen_token).await.unwrap()
    }

    /// Connects the Screen as `connect` does, or returns the status of a refusal.
    pub async fn try_connect(&self, screen_token: &str) -> Result<FakeScreen, StatusCode> {
        let url = format!("ws://{}/api/screen?token={screen_token}", self.address);
        match tokio_tungstenite::connect_async(url).await {
            Ok((socket, _)) => Ok(FakeScreen { socket }),
            Err(tungstenite::Error::Http(refusal)) => Err(refusal.status()),
            Err(error) => panic!("the Screen couldn't connect: {error}"),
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

    /// Says that it shows the Media File, a minute in.
    pub async fn show(&mut self, media_file_id: impl Serialize, is_paused: bool) {
        self.report(json!({
            "kind": "shown",
            "snapshot": {
                "media_file_id": media_file_id,
                "position_seconds": 60.0,
                "is_paused": is_paused,
                "tracks": { "audio_track_id": null, "text_track_id": null },
                "quality": null,
            },
            "audio_tracks": [],
            "text_tracks": [],
            "qualities": [],
        }))
        .await;
    }
}
