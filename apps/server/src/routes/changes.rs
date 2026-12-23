//! The changes stream, which tells an app what to reload, as Server-Sent Events.

use std::{convert::Infallible, time::Duration};

use axum::{
    extract::State,
    response::{
        IntoResponse,
        sse::{Event, KeepAlive, Sse},
    },
};
use futures_util::{StreamExt as _, stream};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    AppContext,
    changes::{Change, Changes},
    domain::accounts::users::CurrentUser,
};

/// The time without a change after which the stream sends a `ping`, which the apps' watchdog waits
/// for to tell a quiet stream from a broken one
const PING_EVERY: Duration = Duration::from_secs(15);

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::new().routes(routes!(stream_changes))
}

/// Streams what changes for the signed-in User, so that their app reloads what a change names.
///
/// The response body stays open, as Server-Sent Events: each `message` event carries a change,
/// and a `ping` event, at once then every 15 seconds without a change, shows that the stream is
/// alive. Read it with an SSE reader, such as `eventsource`, rather than with the generated
/// client, which waits for a whole response.
///
/// The stream ends when the server stops, or when the app falls so far behind that changes were
/// dropped: the app then opens another stream, and reloads what it shows.
#[utoipa::path(
    get,
    path = "/changes",
    responses(
        (status = OK, body = Change, content_type = "text/event-stream", description = "The changes for the User, one `message` event each, until the stream ends"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn stream_changes(
    State(changes): State<Changes>,
    current_user: CurrentUser,
) -> impl IntoResponse {
    // A `ping` event rather than the comment EventSource keeps to itself. Its data is only there
    // because EventSource drops an event without any
    let ping = Event::default().event("ping").data("alive");

    let change_events = changes.subscribe(&current_user).map(|change| {
        let event = Event::default()
            .json_data(change)
            .expect("a change is JSON");
        Ok::<_, Infallible>(event)
    });
    // The first `ping` goes out at once: iOS only tells the app that the stream is open once its
    // first bytes arrive
    let events = stream::iter([Ok(ping.clone())]).chain(change_events);
    let keep_alive = KeepAlive::new().interval(PING_EVERY).event(ping);

    // Asks nginx, which self-hosters often put in front of the server, to send each event as it
    // comes rather than buffer the response. Nothing compresses the stream either: Android's
    // `expo/fetch` holds small compressed chunks back
    let headers = [("x-accel-buffering", "no")];
    (headers, Sse::new(events).keep_alive(keep_alive))
}
