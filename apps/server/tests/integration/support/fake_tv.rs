//! A TV that WatchClub's receiver page runs on, which talks to a real server: a WebSocket needs a
//! connection of its own.

use std::{net::Ipv4Addr, time::Duration};

use futures_util::{SinkExt as _, StreamExt as _};
use serde_json::Value;
use tokio::{
    net::{TcpListener, TcpStream},
    time,
};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, tungstenite::Message};
use watch_club::AppContext;

/// The time a test waits for a message before it gives up
const MESSAGE_TIMEOUT: Duration = Duration::from_secs(10);

/// A server that TVs connect to, until the test ends.
pub struct TvServer {
    address: String,
}

/// A connected TV.
pub struct FakeTv {
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
}

impl TvServer {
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
    pub async fn connect_tv(&self, token: &str) -> FakeTv {
        let url = format!("ws://{}/api/tv?token={token}", self.address);
        let (socket, _) = tokio_tungstenite::connect_async(url).await.unwrap();
        FakeTv { socket }
    }
}

impl FakeTv {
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
