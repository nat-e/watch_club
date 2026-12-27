//! Changes: the signals that something a User sees changed, which the apps listen to so that they
//! reload it instead of asking again and again.
//!
//! A change names what changed, never the new data: the app reloads what it shows of it. The
//! domain publishes one once its change is committed, to the audience it concerns, and each
//! signed-in User's stream, which `GET /api/changes` sends, keeps those for them.
//!
//! An Instance runs one server, whose jobs run in its own process, so a channel in memory reaches
//! every stream. A stream that falls behind ends, and its app reconnects and reloads what it
//! shows, rather than miss a change.

use futures_util::Stream;
use serde::Serialize;
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;
use utoipa::ToSchema;

use crate::domain::{
    accounts::users::{CurrentUser, UserId},
    contents::ContentId,
};

/// The number of changes a stream can fall behind by before it ends. A burst publishes one per
/// Content, such as a Media Import that brings in a season of a TV Show
const MAX_CHANGES_BEHIND: usize = 256;

/// Something that changed, which the apps reload: its kind, and the ID of what it's about, unless
/// there's only one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Change {
    /// What the Content's Play or Request button offers changed
    Availability { content_id: ContentId },
    /// What any Content's Play or Request button offers may have changed, as a Source was added or
    /// deleted
    EveryAvailability,
    /// What the User watched of the Content changed
    WatchProgress { content_id: ContentId },
    /// What the Remote shows of the User's Playback Session changed, or the Screen it plays on
    PlaybackSession,
    /// Who is Watching Now changed, or what they watch
    WatchingNow,
    /// A User finished something, which the Activity Feed shows
    ActivityFeed,
}

/// The Users a change concerns, which the other Users' streams leave out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Audience {
    Everyone,
    /// One User, such as for a Content Request only they follow
    User(UserId),
    InstanceAdministrator,
}

impl Audience {
    /// Returns whether the User is one of the audience.
    fn includes(self, user: &CurrentUser) -> bool {
        match self {
            Self::Everyone => true,
            Self::User(user_id) => user_id == user.id,
            Self::InstanceAdministrator => user.is_instance_administrator,
        }
    }
}

/// The changes the server publishes, which every signed-in User's stream reads from. It's part of
/// `AppContext`, so that any domain can publish one.
#[derive(Clone, Debug)]
pub struct Changes {
    published_changes: broadcast::Sender<PublishedChange>,
    /// Ends the streams when the server stops, which graceful shutdown waits for
    shutdown: CancellationToken,
}

impl Changes {
    pub fn new(shutdown: CancellationToken) -> Self {
        Self {
            published_changes: broadcast::Sender::new(MAX_CHANGES_BEHIND),
            shutdown,
        }
    }

    /// Tells the audience's streams that this changed. Call it once the change is committed, so
    /// that an app that reloads at once reads it.
    pub fn publish(&self, change: Change, audience: Audience) {
        // Nobody listening is the common case: no app is open
        let _ = self
            .published_changes
            .send(PublishedChange { change, audience });
    }

    /// Returns the changes for the User, from now on.
    ///
    /// The stream ends when the server stops, or when it falls so far behind that changes were
    /// dropped: its app then opens another, and reloads what it shows.
    pub fn subscribe(&self, current_user: &CurrentUser) -> impl Stream<Item = Change> + use<> {
        let subscription = Subscription {
            published_changes: self.published_changes.subscribe(),
            shutdown: self.shutdown.clone(),
            user: current_user.clone(),
        };
        futures_util::stream::unfold(subscription, async |mut subscription| {
            let change = subscription.next().await?;
            Some((change, subscription))
        })
    }
}

/// A change on its way to its audience.
#[derive(Clone, Copy, Debug)]
struct PublishedChange {
    change: Change,
    audience: Audience,
}

/// A User's place in the changes, which their stream reads one by one.
struct Subscription {
    published_changes: broadcast::Receiver<PublishedChange>,
    shutdown: CancellationToken,
    /// The User the stream is for, whom each change's audience either takes in or leaves out
    user: CurrentUser,
}

impl Subscription {
    /// Returns the next change for the User, or None once the stream ends.
    async fn next(&mut self) -> Option<Change> {
        loop {
            let received_change = tokio::select! {
                () = self.shutdown.cancelled() => return None,
                received_change = self.published_changes.recv() => received_change,
            };
            match received_change {
                Ok(published_change) if published_change.audience.includes(&self.user) => {
                    return Some(published_change.change);
                }
                // For other Users
                Ok(_) => {}
                // The stream fell behind, and changes were dropped, or the server is stopping
                Err(_) => return None,
            }
        }
    }
}
