//! The active Screen of each User, in memory: it's only true while its Screen is connected, so a row
//! would be wrong after a crash. After a restart, the Screens connect again by themselves, and the
//! first one back is the active one.

use std::{
    cmp::Reverse,
    collections::HashMap,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use tokio::{
    sync::mpsc::{self, UnboundedReceiver, UnboundedSender},
    time::Instant,
};

use super::{
    Screen, ScreenId,
    casting::PlayerSnapshot,
    remote::{NoScreen, ScreenCommand},
    screen_connection::{ScreenMessage, ShownPlayback},
};
use crate::{
    changes::{Audience, Change, Changes},
    domain::{accounts::users::UserId, library::media_files::MediaFileId},
};

/// How long after a cast its TV can take over from the Player
const TIME_TO_TAKE_OVER: Duration = Duration::from_secs(30);

/// The Screen that has each User's Playback Session, with what it last said it shows. Part of
/// `AppContext`, so that a request of the Remote reaches the connection of its Screen: an Instance
/// runs one server.
///
/// It tells the apps when what it says changes: the User's own, and everyone's for Watching Now.
#[derive(Clone, Debug)]
pub struct Screens {
    sessions: Arc<Mutex<Sessions>>,
    changes: Changes,
}

#[derive(Debug, Default)]
struct Sessions {
    by_user: HashMap<UserId, Session>,
    /// How many times a User started watching a Media File, which numbers the next one
    start_count: u64,
}

/// The Playback Session of one User.
#[derive(Debug, Default)]
struct Session {
    /// The last Screen that the User played on. It stays while it isn't connected, and once they
    /// stopped it, so that no other Screen takes the session by itself
    active: Option<ActiveScreen>,
    /// The last cast whose TV isn't there yet
    cast: Option<PendingCast>,
    /// None unless the User is Watching Now
    watching: Option<Watching>,
}

#[derive(Debug)]
struct ActiveScreen {
    screen: Screen,
    /// Whether the User stopped it: it can't come back until they play on it again
    is_stopped: bool,
    connection: Option<Connection>,
    /// None while it isn't connected, and until its first report
    last_shown: Option<LastShown>,
    /// What a TV has to open as it takes over, until it says what it shows: it can lose its first
    /// connection before it hears it
    cast_command: Option<ScreenCommand>,
}

#[derive(Debug)]
struct Connection {
    id: ConnectionId,
    /// Unbounded, as it only holds what a User presses, for as long as their Screen stays silent
    messages: UnboundedSender<ScreenMessage>,
}

/// Tells the connections of one Screen apart, as it can come back before its last one ends. A newer
/// connection has a greater one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ConnectionId(u64);

impl ConnectionId {
    /// Returns the ID of a connection that opens now.
    pub(super) fn next() -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        Self(NEXT_ID.fetch_add(1, Ordering::Relaxed))
    }
}

/// What a Screen last said it shows, and when.
#[derive(Clone, Debug)]
struct LastShown {
    playback: ShownPlayback,
    reported_at: Instant,
}

/// A cast that waits for its TV.
#[derive(Debug)]
struct PendingCast {
    tv_id: ScreenId,
    player_id: ScreenId,
    /// What the Player showed, which the TV goes on from
    shown: PlayerSnapshot,
    started_at: Instant,
}

#[derive(Clone, Copy, Debug)]
struct Watching {
    media_file_id: MediaFileId,
    /// Greater than that of the Users who started before. Unlike a time, no two are the same
    start_number: u64,
}

/// How a Screen got its connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ConnectedAs {
    /// It took over from the Player that cast to it
    CastTarget,
    /// It already had the session, or no other Screen had it
    ActiveScreen,
}

impl Screens {
    pub fn new(changes: Changes) -> Self {
        Self {
            sessions: Arc::default(),
            changes,
        }
    }

    /// Returns the User's connected Screen, with what it shows now: it played on since it said so.
    /// None without one, and until it says what it shows.
    pub(super) fn active_screen(&self, user_id: UserId) -> Option<(Screen, ShownPlayback)> {
        let sessions = self.lock();
        let active = sessions.by_user.get(&user_id)?.active.as_ref()?;
        let shown = active.last_shown.as_ref()?;
        Some((active.screen.clone(), shown.now()))
    }

    /// Returns whether a Screen of the User other than this one is connected.
    pub(super) fn is_another_connected(&self, user_id: UserId, screen_id: ScreenId) -> bool {
        self.lock()
            .by_user
            .get(&user_id)
            .and_then(|session| session.active.as_ref())
            .is_some_and(|active| active.screen.id != screen_id && active.connection.is_some())
    }

    /// Has the User's connected Screen play the Media File, from where the User stopped in it, unless
    /// it already does. Returns false when the Screen is gone.
    pub(super) fn open_on_active_screen(
        &self,
        user_id: UserId,
        media_file_id: MediaFileId,
    ) -> bool {
        let already_plays = self
            .active_screen(user_id)
            .is_some_and(|(_, shown)| shown.snapshot.media_file_id == media_file_id);
        already_plays
            || self
                .send_command(
                    user_id,
                    ScreenCommand::Open {
                        media_file_id,
                        position: None,
                        tracks: None,
                        quality: None,
                        is_paused: false,
                    },
                )
                .is_ok()
    }

    /// Gives the User's Playback Session to the Screen they press Play on. The one that had it hears
    /// that it lost it.
    pub(super) fn play_on(&self, user_id: UserId, screen: Screen) {
        let was_shown = self.update(user_id, |session| {
            // The User moved on from their last cast
            session.cast = None;
            match &mut session.active {
                Some(active) if active.screen.id == screen.id => {
                    active.is_stopped = false;
                    active.screen = screen;
                    false
                }
                active => {
                    let last = active.replace(ActiveScreen::new(screen));
                    last.is_some_and(ActiveScreen::release)
                }
            }
        });
        if was_shown {
            self.announce_session(user_id);
        }
    }

    /// Returns whether the Screen has the User's Playback Session, which it gets when no Screen has it,
    /// as after a restart. A Screen that the User stopped no longer has it.
    pub(super) fn claim(&self, user_id: UserId, screen: &Screen) -> bool {
        self.update(user_id, |session| {
            let active = session
                .active
                .get_or_insert_with(|| ActiveScreen::new(screen.clone()));
            active.has_session(screen.id)
        })
    }

    /// Returns whether the Screen can save where the User is, as `claim` does. One that the User
    /// stopped still can, until they play again: it says where it stopped.
    pub(super) fn can_save_position(&self, user_id: UserId, screen: &Screen) -> bool {
        self.claim(user_id, screen)
            || self
                .lock()
                .by_user
                .get(&user_id)
                .and_then(|session| session.active.as_ref())
                .is_some_and(|active| active.screen.id == screen.id)
    }

    /// Lets this TV take over from the Player for 30 seconds, to go on with what the Player shows.
    /// Returns false when another Screen has the User's Playback Session.
    pub(super) fn wait_for_cast(
        &self,
        user_id: UserId,
        player_id: ScreenId,
        tv_id: ScreenId,
        shown: PlayerSnapshot,
    ) -> bool {
        self.update(user_id, |session| {
            if !session.is_free_for(player_id) {
                return false;
            }
            session.cast = Some(PendingCast {
                tv_id,
                player_id,
                shown,
                started_at: Instant::now(),
            });
            true
        })
    }

    /// Connects the Screen, and returns what it hears from then on. An older connection of the same
    /// Screen hears that it lost the session, such as one of a duplicated tab.
    ///
    /// Returns None when another Screen has the User's Playback Session, when the User stopped this
    /// one, or when a newer connection of it is already there.
    pub(super) fn connect(
        &self,
        user_id: UserId,
        screen: &Screen,
        connection_id: ConnectionId,
    ) -> Option<(ConnectedAs, UnboundedReceiver<ScreenMessage>)> {
        let connected = self.update(user_id, |session| {
            let connected_as = if session.start_cast_on(screen) {
                ConnectedAs::CastTarget
            } else {
                ConnectedAs::ActiveScreen
            };
            let active = session
                .active
                .get_or_insert_with(|| ActiveScreen::new(screen.clone()));
            let messages = active.connect(screen.id, connection_id)?;
            Some((connected_as, messages))
        });

        if matches!(connected, Some((ConnectedAs::CastTarget, _))) {
            self.announce_session(user_id);
        }
        connected
    }

    /// Disconnects the Screen, unless a newer connection of it replaced this one, or it lost the
    /// session. It can come back: meanwhile, it shows nowhere.
    pub(super) fn disconnect(
        &self,
        user_id: UserId,
        screen_id: ScreenId,
        connection_id: ConnectionId,
    ) {
        let was_shown = self.update(user_id, |session| {
            let Some(active) = session.connected_as(screen_id, connection_id) else {
                return false;
            };
            active.connection = None;
            active.last_shown.take().is_some()
        });
        if was_shown {
            self.announce_session(user_id);
        }
    }

    /// Remembers what the Screen says it shows, unless this connection of it was replaced.
    pub(super) fn save_shown(
        &self,
        user_id: UserId,
        screen_id: ScreenId,
        connection_id: ConnectionId,
        playback: ShownPlayback,
    ) {
        let is_saved = self.update(user_id, |session| {
            let Some(active) = session.connected_as(screen_id, connection_id) else {
                return false;
            };
            active.cast_command = None;
            active.last_shown = Some(LastShown {
                playback,
                reported_at: Instant::now(),
            });
            true
        });
        if is_saved {
            self.announce_session(user_id);
        }
    }

    /// Sends the command to the User's connected Screen. Stop also disconnects it at once, for good.
    pub(super) fn send_command(
        &self,
        user_id: UserId,
        command: ScreenCommand,
    ) -> Result<(), NoScreen> {
        let is_stop = matches!(command, ScreenCommand::Stop);
        let is_sent = self.update(user_id, |session| {
            let Some(active) = &mut session.active else {
                return false;
            };
            let is_sent = active.connection.as_ref().is_some_and(|connection| {
                let message = ScreenMessage::Command { command };
                connection.messages.send(message).is_ok()
            });
            if is_sent && is_stop {
                active.is_stopped = true;
                active.connection = None;
                active.last_shown = None;
            }
            is_sent
        });

        if !is_sent {
            return Err(NoScreen);
        }
        if is_stop {
            self.announce_session(user_id);
        }
        Ok(())
    }

    /// Returns the Users Watching Now but this one, with the Media File each plays, the last to start
    /// first.
    pub(super) fn list_others_watching(&self, user_id: UserId) -> Vec<(UserId, MediaFileId)> {
        let mut others: Vec<(UserId, Watching)> = self
            .lock()
            .by_user
            .iter()
            .filter(|(other_id, _)| **other_id != user_id)
            .filter_map(|(other_id, session)| Some((*other_id, session.watching?)))
            .collect();
        others.sort_by_key(|(_, watching)| Reverse(watching.start_number));
        others
            .into_iter()
            .map(|(other_id, watching)| (other_id, watching.media_file_id))
            .collect()
    }

    /// Changes the User's Playback Session, and tells everyone when they start or stop Watching Now, or
    /// move to another Media File.
    fn update<T>(&self, user_id: UserId, change: impl FnOnce(&mut Session) -> T) -> T {
        let mut sessions = self.lock();
        let Sessions {
            by_user,
            start_count,
        } = &mut *sessions;
        let session = by_user.entry(user_id).or_default();
        let result = change(session);

        let now_watched = session.watched_media_file_id();
        let last_watched = session.watching.map(|watching| watching.media_file_id);
        let has_changed = now_watched != last_watched;
        if has_changed {
            *start_count += 1;
            session.watching = now_watched.map(|media_file_id| Watching {
                media_file_id,
                start_number: *start_count,
            });
        }
        drop(sessions);

        if has_changed {
            self.changes
                .publish(Change::WatchingNow, Audience::Everyone);
        }
        result
    }

    /// Tells the User's apps that their Screen changed, or what it shows.
    fn announce_session(&self, user_id: UserId) {
        self.changes
            .publish(Change::PlaybackSession, Audience::User(user_id));
    }

    /// Returns the sessions, also after a panic: nothing leaves them half-changed.
    fn lock(&self) -> MutexGuard<'_, Sessions> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Session {
    /// Returns whether the Screen with this ID has the session, or can have it as no other one does.
    fn is_free_for(&self, screen_id: ScreenId) -> bool {
        self.active
            .as_ref()
            .is_none_or(|active| active.has_session(screen_id))
    }

    /// Has the TV take over from the Player that cast to it, if it still can. Returns whether it did.
    ///
    /// What the Player showed stays until the TV says what it shows.
    fn start_cast_on(&mut self, tv: &Screen) -> bool {
        let Some(cast) = self.cast.take_if(|cast| cast.tv_id == tv.id) else {
            return false;
        };
        let is_in_time = cast.started_at.elapsed() < TIME_TO_TAKE_OVER;
        if !is_in_time || !self.is_free_for(cast.player_id) {
            return false;
        }

        let PlayerSnapshot {
            media_file_id,
            position,
            is_paused,
            tracks,
            ref quality,
        } = cast.shown;
        let mut target = ActiveScreen::new(tv.clone());
        target.cast_command = Some(ScreenCommand::Open {
            media_file_id,
            position: Some(position),
            tracks: Some(tracks),
            quality: quality.clone(),
            is_paused,
        });

        let mut player = self.active.replace(target);
        let last_shown = player.as_mut().and_then(|player| player.last_shown.take());
        if let Some(player) = player {
            player.release();
        }
        if let Some(target) = &mut self.active {
            target.last_shown = Some(LastShown::from_cast(cast.shown, last_shown));
        }
        true
    }

    /// Returns the active Screen when it's this one, on this connection.
    fn connected_as(
        &mut self,
        screen_id: ScreenId,
        connection_id: ConnectionId,
    ) -> Option<&mut ActiveScreen> {
        self.active.as_mut().filter(|active| {
            active.screen.id == screen_id
                && active
                    .connection
                    .as_ref()
                    .is_some_and(|connection| connection.id == connection_id)
        })
    }

    /// Returns the Media File that the User is Watching Now, on a connected Screen that isn't paused.
    fn watched_media_file_id(&self) -> Option<MediaFileId> {
        let active = self.active.as_ref()?;
        let snapshot = &active.last_shown.as_ref()?.playback.snapshot;
        (active.connection.is_some() && !snapshot.is_paused).then_some(snapshot.media_file_id)
    }
}

impl ActiveScreen {
    const fn new(screen: Screen) -> Self {
        Self {
            screen,
            is_stopped: false,
            connection: None,
            last_shown: None,
            cast_command: None,
        }
    }

    fn has_session(&self, screen_id: ScreenId) -> bool {
        self.screen.id == screen_id && !self.is_stopped
    }

    /// Connects the Screen, as `Screens::connect` does.
    fn connect(
        &mut self,
        screen_id: ScreenId,
        connection_id: ConnectionId,
    ) -> Option<UnboundedReceiver<ScreenMessage>> {
        let has_newer = self
            .connection
            .as_ref()
            .is_some_and(|connection| connection.id > connection_id);
        if !self.has_session(screen_id) || has_newer {
            return None;
        }

        let (messages, heard_messages) = mpsc::unbounded_channel();
        if let Some(command) = &self.cast_command {
            let command = command.clone();
            let _ = messages.send(ScreenMessage::Command { command });
        }
        let connection = Connection {
            id: connection_id,
            messages,
        };
        if let Some(older) = self.connection.replace(connection) {
            older.release();
        }
        Some(heard_messages)
    }

    /// Tells the Screen that it lost the session. Returns whether the apps showed it until now.
    fn release(self) -> bool {
        if let Some(connection) = self.connection {
            connection.release();
        }
        self.last_shown.is_some()
    }
}

impl Connection {
    /// Ends the connection, which first hears that its Screen lost the session.
    fn release(self) {
        // One that's ending has nothing more to hear
        let _ = self.messages.send(ScreenMessage::Released);
    }
}

impl LastShown {
    /// Returns what a TV shows as it takes over: what the Player cast, among the tracks that the Player
    /// offered.
    fn from_cast(cast: PlayerSnapshot, last_shown: Option<Self>) -> Self {
        let (audio_tracks, text_tracks, qualities) = last_shown
            .map(|Self { playback, .. }| {
                (
                    playback.audio_tracks,
                    playback.text_tracks,
                    playback.qualities,
                )
            })
            .unwrap_or_default();
        Self {
            playback: ShownPlayback {
                snapshot: cast,
                audio_tracks,
                text_tracks,
                qualities,
            },
            reported_at: Instant::now(),
        }
    }

    /// Returns it at its position now.
    fn now(&self) -> ShownPlayback {
        let mut playback = self.playback.clone();
        let snapshot = &mut playback.snapshot;
        if !snapshot.is_paused {
            snapshot.position = snapshot.position.saturating_add(self.reported_at.elapsed());
        }
        playback
    }
}
