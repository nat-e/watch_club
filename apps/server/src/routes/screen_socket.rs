//! What the sockets of the Screens share: `tv`'s and `player_socket`'s. Their messages are JSON
//! objects, and a Screen that falls silent counts as gone.

use std::time::Duration;

use axum::extract::ws::Message;
use futures_util::{Sink, SinkExt as _, Stream, StreamExt as _, stream};
use serde::{Serialize, de::DeserializeOwned};
use tokio::time::{self, Instant, Interval};
use tracing::Level;

/// How often the server sends a ping, which the Screen answers
const PING_EVERY: Duration = Duration::from_secs(15);

/// How long the server hears nothing from a Screen before it counts as gone. Twice the time between
/// two pings, so one lost ping doesn't disconnect it
const SILENCE_TIMEOUT: Duration = Duration::from_secs(30);

/// Returns the times to ping a Screen that just connected.
pub(super) fn ping_interval() -> Interval {
    time::interval_at(Instant::now() + PING_EVERY, PING_EVERY)
}

/// Returns the Screen's reports, until it leaves or falls silent.
pub(super) fn read_reports<R: DeserializeOwned, E>(
    frames: impl Stream<Item = Result<Message, E>> + Unpin,
) -> impl Stream<Item = R> {
    stream::unfold(frames, async |mut frames| {
        loop {
            let frame = time::timeout(SILENCE_TIMEOUT, frames.next())
                .await
                .ok()??
                .ok()?;
            let Message::Text(text) = frame else {
                continue;
            };

            match serde_json::from_str(&text) {
                Ok(report) => return Some((report, frames)),
                Err(error) => tracing::event!(
                    name: "playback_sessions.screen.report_unreadable",
                    Level::WARN,
                    exception.message = %error,
                    "a Screen sent something other than a report",
                ),
            }
        }
    })
}

/// Sends the message to the Screen, unless it left.
pub(super) async fn send(
    to_screen: &mut (impl Sink<Message, Error = axum::Error> + Unpin),
    message: &impl Serialize,
) -> Result<(), axum::Error> {
    let json = serde_json::to_string(message).expect("a message is JSON");
    to_screen.send(Message::Text(json.into())).await
}

#[cfg(test)]
mod tests {
    use std::{convert::Infallible, pin::pin};

    use futures_util::future;

    use super::*;
    use crate::domain::playback_sessions::PlayerReport;

    #[tokio::test(start_paused = true)]
    async fn counts_a_screen_silent_for_30_seconds_as_gone() {
        let started_at = Instant::now();
        // It answers a ping after 15 seconds, then nothing more, though its socket stays open
        let pong = stream::once(async {
            time::sleep(Duration::from_secs(15)).await;
            Ok::<_, Infallible>(Message::Text(r#"{"kind":"pong"}"#.into()))
        });
        let frames = Box::pin(pong.chain(stream::once(future::pending())));
        let mut reports = pin!(read_reports(frames));

        assert_eq!(reports.next().await, Some(PlayerReport::Pong));
        assert_eq!(reports.next().await, None);
        assert_eq!(started_at.elapsed(), Duration::from_secs(45));
    }
}
