//! The active Screen of each User, in memory: it's only true while its Screen is connected, so a row
//! would be wrong after a crash. After a restart, the Screens connect again by themselves, and the
//! first one back is the active one.

use std::{
    cmp::Reverse,
    collections::HashMap,
    mem,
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
    state: ScreenState,
}

#[derive(Debug)]
enum ScreenState {
    /// It can come back. Meanwhile, it shows nowhere
    Disconnected {
        /// For a TV that lost its connection before it said what it shows
        unopened_cast: Option<UnopenedCast>,
    },
    /// The User stopped it: it can't come back until they play on it again
    Stopped,
    Connected(Connection),
}

#[derive(Debug)]
struct Connection {
    id: ConnectionId,
    /// Unbounded, as it only holds what a User presses, for as long as their Screen stays silent
    messages: UnboundedSender<ScreenMessage>,
    shown: Shown,
}

/// What a connected Screen shows, as far as the server knows.
#[derive(Debug)]
enum Shown {
    /// It hasn't said yet
    Unknown,
    /// It's a TV that hasn't said yet, and that a Player cast this to
    Cast(UnopenedCast),
    Reported(LastShown),
}

/// A cast that its TV took over, until the TV says what it shows.
#[derive(Debug)]
struct UnopenedCast {
    /// What the TV has to open. It hears it on each connection, as it can lose one before that
    open: ScreenCommand,
    /// What the Player showed, which the apps show meanwhile
    shown: LastShown,
}

/// The unique ID of a connection, as a Screen can come back before its last one ends. A newer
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
        Some((active.screen.clone(), active.shown()?.now()))
    }

    /// Returns whether a Screen of the User other than this one is connected.
    pub(super) fn is_another_connected(&self, user_id: UserId, screen_id: ScreenId) -> bool {
        let mut sessions = self.lock();
        sessions
            .by_user
            .get_mut(&user_id)
            .is_some_and(|session| session.connected_other_than(screen_id).is_some())
    }

    /// Has the User's connected Screen play the Media File that they press Play on in another one, from
    /// where they stopped in it, unless it already plays it. Returns false when no Screen other than the
    /// asking one is connected.
    pub(super) fn open_on_another(
        &self,
        user_id: UserId,
        asking_screen_id: ScreenId,
        media_file_id: MediaFileId,
    ) -> bool {
        self.update(user_id, |session| {
            let Some(connection) = session.connected_other_than(asking_screen_id) else {
                return false;
            };
            let already_plays = connection
                .shown
                .last()
                .is_some_and(|shown| shown.playback.snapshot.media_file_id == media_file_id);
            already_plays
                || session.send_command(ScreenCommand::Open {
                    media_file_id,
                    position: None,
                    tracks: None,
                    quality: None,
                    is_paused: false,
                })
        })
    }

    /// Gives the User's Playback Session to the Screen they press Play on. The one that had it hears
    /// that it lost it.
    pub(super) fn play_on(&self, user_id: UserId, screen: Screen) {
        let was_shown = self.update(user_id, |session| {
            // The User moved on from their last cast
            session.cast = None;
            match &mut session.active {
                Some(active) if active.screen.id == screen.id => {
                    active.screen = screen;
                    if matches!(active.state, ScreenState::Stopped) {
                        active.state = ScreenState::Disconnected {
                            unopened_cast: None,
                        };
                    }
                    false
                }
                active => {
                    let last = active.replace(ActiveScreen::new(screen));
                    let was_shown = last.as_ref().is_some_and(|last| last.shown().is_some());
                    if let Some(last) = last {
                        last.release();
                    }
                    was_shown
                }
            }
        });
        if was_shown {
            self.announce_session(user_id);
        }
    }

    /// Returns whether the Screen, which moves to another Media File, has the User's Playback Session. It
    /// gets it when no Screen has it, as after a restart. A Screen that the User stopped no longer has it.
    pub(super) fn claim(&self, user_id: UserId, screen: &Screen) -> bool {
        self.update(user_id, |session| {
            let has_session = session
                .active
                .get_or_insert_with(|| ActiveScreen::new(screen.clone()))
                .has_session(screen.id);
            if has_session {
                // A TV that comes later would bring the last video back
                session.cast = None;
            }
            has_session
        })
    }

    /// Returns whether the Screen can save where the User is, as `claim` does. One that the User
    /// stopped still can, until they play again: it says where it stopped.
    pub(super) fn can_save_position(&self, user_id: UserId, screen: &Screen) -> bool {
        self.update(user_id, |session| {
            let active = session
                .active
                .get_or_insert_with(|| ActiveScreen::new(screen.clone()));
            active.screen.id == screen.id
        })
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
            let heard_messages = active.connect(screen.id, connection_id)?;
            let shows_a_cast = matches!(
                active.state,
                ScreenState::Connected(Connection {
                    shown: Shown::Cast(_),
                    ..
                })
            );
            Some((connected_as, heard_messages, shows_a_cast))
        });

        let (connected_as, heard_messages, shows_a_cast) = connected?;
        if shows_a_cast {
            self.announce_session(user_id);
        }
        Some((connected_as, heard_messages))
    }

    /// Disconnects the Screen, unless a newer connection of it replaced this one, or it lost the
    /// session. It can come back: meanwhile, it shows nowhere.
    pub(super) fn disconnect(&self, user_id: UserId, connection_id: ConnectionId) {
        let was_shown = self.update(user_id, |session| {
            session
                .active_on(connection_id)
                .is_some_and(ActiveScreen::disconnect)
        });
        if was_shown {
            self.announce_session(user_id);
        }
    }

    /// Remembers what the Screen says it shows, unless this connection of it was replaced.
    pub(super) fn save_shown(
        &self,
        user_id: UserId,
        connection_id: ConnectionId,
        playback: ShownPlayback,
    ) {
        let is_saved = self.update(user_id, |session| {
            let connection = session
                .active_on(connection_id)
                .and_then(ActiveScreen::connection);
            let Some(connection) = connection else {
                return false;
            };
            connection.shown = Shown::Reported(LastShown {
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
        let is_sent = self.update(user_id, |session| session.send_command(command));

        if !is_sent {
            return Err(NoScreen);
        }
        if is_stop {
            self.announce_session(user_id);
        }
        Ok(())
    }

    /// Returns the Users Watching Now, with the Media File each plays: this User first, then the others,
    /// the last to start first.
    pub(super) fn list_watching_for(&self, user_id: UserId) -> Vec<(UserId, MediaFileId)> {
        let mut watchers: Vec<(UserId, Watching)> = self
            .lock()
            .by_user
            .iter()
            .filter_map(|(watcher_id, session)| Some((*watcher_id, session.watching?)))
            .collect();
        watchers.sort_by_key(|(watcher_id, watching)| {
            let is_another_user = *watcher_id != user_id;
            (is_another_user, Reverse(watching.start_number))
        });
        watchers
            .into_iter()
            .map(|(watcher_id, watching)| (watcher_id, watching.media_file_id))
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

        let player = self.active.take();
        let player_shown = player.as_ref().and_then(ActiveScreen::shown);
        let unopened_cast = UnopenedCast::new(cast.shown, player_shown);
        self.active = Some(ActiveScreen {
            screen: tv.clone(),
            state: ScreenState::Disconnected {
                unopened_cast: Some(unopened_cast),
            },
        });
        if let Some(player) = player {
            player.release();
        }
        true
    }

    /// Returns the active Screen when it's connected with this connection.
    fn active_on(&mut self, connection_id: ConnectionId) -> Option<&mut ActiveScreen> {
        self.active.as_mut().filter(|active| {
            matches!(&active.state, ScreenState::Connected(connection) if connection.id == connection_id)
        })
    }

    /// Returns the connection of the active Screen, unless it's this one.
    fn connected_other_than(&mut self, screen_id: ScreenId) -> Option<&mut Connection> {
        self.active
            .as_mut()
            .filter(|active| active.screen.id != screen_id)
            .and_then(ActiveScreen::connection)
    }

    /// Sends the command to the active Screen, as `Screens::send_command` does. Returns whether it's
    /// connected.
    fn send_command(&mut self, command: ScreenCommand) -> bool {
        let Some(active) = &mut self.active else {
            return false;
        };
        let Some(connection) = active.connection() else {
            return false;
        };
        let message = ScreenMessage::Command {
            command: command.clone(),
        };
        if connection.messages.send(message).is_err() {
            return false;
        }

        match command {
            ScreenCommand::Open { .. } => {
                // The User moved on from their casts: a TV that comes later would bring the last video back
                if let Shown::Cast(cast) = &mut connection.shown {
                    cast.open = command;
                }
                self.cast = None;
            }
            ScreenCommand::Stop => active.state = ScreenState::Stopped,
            _ => {}
        }
        true
    }

    /// Returns the Media File that the User is Watching Now, on a connected Screen that isn't paused.
    fn watched_media_file_id(&self) -> Option<MediaFileId> {
        let snapshot = &self.active.as_ref()?.shown()?.playback.snapshot;
        (!snapshot.is_paused).then_some(snapshot.media_file_id)
    }
}

impl ActiveScreen {
    const fn new(screen: Screen) -> Self {
        Self {
            screen,
            state: ScreenState::Disconnected {
                unopened_cast: None,
            },
        }
    }

    fn has_session(&self, screen_id: ScreenId) -> bool {
        self.screen.id == screen_id && !matches!(self.state, ScreenState::Stopped)
    }

    const fn connection(&mut self) -> Option<&mut Connection> {
        match &mut self.state {
            ScreenState::Connected(connection) => Some(connection),
            ScreenState::Disconnected { .. } | ScreenState::Stopped => None,
        }
    }

    /// Returns what the apps show for it, or None while it isn't connected, and until it says it.
    const fn shown(&self) -> Option<&LastShown> {
        match &self.state {
            ScreenState::Connected(connection) => connection.shown.last(),
            ScreenState::Disconnected { .. } | ScreenState::Stopped => None,
        }
    }

    /// Connects the Screen, as `Screens::connect` does.
    fn connect(
        &mut self,
        screen_id: ScreenId,
        connection_id: ConnectionId,
    ) -> Option<UnboundedReceiver<ScreenMessage>> {
        if self.screen.id != screen_id {
            return None;
        }
        let shown = match &mut self.state {
            ScreenState::Stopped => return None,
            ScreenState::Connected(newer) if newer.id > connection_id => return None,
            ScreenState::Connected(older) => {
                older.release();
                mem::replace(&mut older.shown, Shown::Unknown)
            }
            ScreenState::Disconnected { unopened_cast } => {
                unopened_cast.take().map_or(Shown::Unknown, Shown::Cast)
            }
        };

        let (messages, heard_messages) = mpsc::unbounded_channel();
        if let Shown::Cast(cast) = &shown {
            let command = cast.open.clone();
            let _ = messages.send(ScreenMessage::Command { command });
        }
        self.state = ScreenState::Connected(Connection {
            id: connection_id,
            messages,
            shown,
        });
        Some(heard_messages)
    }

    /// Disconnects the Screen, which can come back. Returns whether the apps showed it until now.
    fn disconnect(&mut self) -> bool {
        let was_shown = self.shown().is_some();
        let unopened_cast = self.connection().and_then(|connection| {
            match mem::replace(&mut connection.shown, Shown::Unknown) {
                Shown::Cast(cast) => Some(cast),
                Shown::Unknown | Shown::Reported(_) => None,
            }
        });
        self.state = ScreenState::Disconnected { unopened_cast };
        was_shown
    }

    /// Tells the Screen that it lost the session.
    fn release(mut self) {
        if let Some(connection) = self.connection() {
            connection.release();
        }
    }
}

impl Connection {
    /// Tells the Screen that it lost the session. The connection ends as it's dropped.
    fn release(&self) {
        // One that's ending has nothing more to hear
        let _ = self.messages.send(ScreenMessage::Released);
    }
}

impl Shown {
    const fn last(&self) -> Option<&LastShown> {
        match self {
            Self::Unknown => None,
            Self::Cast(cast) => Some(&cast.shown),
            Self::Reported(shown) => Some(shown),
        }
    }
}

impl UnopenedCast {
    /// Returns the cast of what the Player showed, among the tracks that the Player last offered.
    fn new(cast: PlayerSnapshot, player_shown: Option<&LastShown>) -> Self {
        let (audio_tracks, text_tracks, qualities) = player_shown
            .map(|LastShown { playback, .. }| {
                (
                    playback.audio_tracks.clone(),
                    playback.text_tracks.clone(),
                    playback.qualities.clone(),
                )
            })
            .unwrap_or_default();
        Self {
            open: ScreenCommand::Open {
                media_file_id: cast.media_file_id,
                position: Some(cast.position),
                tracks: Some(cast.tracks),
                quality: cast.quality.clone(),
                is_paused: cast.is_paused,
            },
            shown: LastShown {
                playback: ShownPlayback {
                    snapshot: cast,
                    audio_tracks,
                    text_tracks,
                    qualities,
                },
                reported_at: Instant::now(),
            },
        }
    }
}

impl LastShown {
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

#[cfg(test)]
mod tests {
    use tokio_util::sync::CancellationToken;
    use uuid::Uuid;

    use super::*;
    use crate::domain::{playback::PlayingTracks, playback_sessions::ScreenKind};

    const FIRST: MediaFileId = MediaFileId::from_bytes([1; 16]);
    const SECOND: MediaFileId = MediaFileId::from_bytes([2; 16]);

    fn ada() -> UserId {
        serde_json::from_value(Uuid::from_u128(1).to_string().into()).unwrap()
    }

    fn laptop() -> Screen {
        Screen {
            id: ScreenId(Uuid::from_u128(2)),
            kind: ScreenKind::Browser,
            name: "Chrome on Mac".to_owned(),
        }
    }

    fn screens() -> Screens {
        Screens::new(Changes::new(CancellationToken::new()))
    }

    fn playing_first() -> PlayerSnapshot {
        PlayerSnapshot {
            media_file_id: FIRST,
            position: Duration::ZERO,
            is_paused: false,
            tracks: PlayingTracks::default(),
            quality: None,
        }
    }

    #[test]
    fn forgets_the_tv_that_the_player_waited_for_once_it_moves_on() {
        let screens = screens();
        let tv = Screen {
            id: ScreenId(Uuid::from_u128(3)),
            kind: ScreenKind::Tv,
            name: "Living Room".to_owned(),
        };
        screens.play_on(ada(), laptop());
        assert!(screens.wait_for_cast(ada(), laptop().id, tv.id, playing_first()));

        assert!(screens.claim(ada(), &laptop()));

        assert!(screens.connect(ada(), &tv, ConnectionId::next()).is_none());
    }

    // While `play` reads the database, the Screen that asks can take the session itself
    #[test]
    fn never_tells_a_screen_to_open_what_it_asks_to_play() {
        let screens = screens();
        screens.play_on(ada(), laptop());
        let connection_id = ConnectionId::next();
        let (_, mut heard) = screens.connect(ada(), &laptop(), connection_id).unwrap();
        let shown = ShownPlayback {
            snapshot: playing_first(),
            audio_tracks: Vec::new(),
            text_tracks: Vec::new(),
            qualities: Vec::new(),
        };
        screens.save_shown(ada(), connection_id, shown);

        assert!(!screens.open_on_another(ada(), laptop().id, SECOND));
        assert!(!screens.open_on_another(ada(), laptop().id, FIRST));
        assert!(heard.try_recv().is_err());
    }

    // A Screen that gave up on a connection opens another one, which can get there first
    #[test]
    fn keeps_the_newer_connection_when_the_older_one_comes_late() {
        let screens = screens();
        let older = ConnectionId::next();
        let newer = ConnectionId::next();
        let (_, mut heard) = screens.connect(ada(), &laptop(), newer).unwrap();

        assert!(screens.connect(ada(), &laptop(), older).is_none());
        assert!(heard.try_recv().is_err());
        screens.disconnect(ada(), older);
        assert!(!heard.is_closed());
    }
}
