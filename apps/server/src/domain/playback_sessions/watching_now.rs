//! The Users Watching Now, in memory: it's only true while the server hears from their Screens, so
//! a row would be wrong after a crash.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use anyhow::Context;
use serde::Serialize;
use sqlx::types::Json;
use sqlx_otel::QueryAnnotateExt;
use tokio::time::{self, Instant};
use tokio_util::sync::CancellationToken;
use utoipa::ToSchema;

use crate::{
    AppContext,
    changes::{Audience, Change, Changes},
    domain::{
        accounts::{
            preferences::Locale,
            users::{CurrentUser, UserId, UserSummary},
        },
        contents::{ContentId, ExternalContentId, Image, MediaNumbers},
        library::media_files::MediaFileId,
    },
};

/// How long a User stays after the last position their Screen saved. It leaves room for a slow start
/// or a short pause, as a Screen saves one every 10 seconds
const TIME_TO_STAY: Duration = Duration::from_mins(1);

/// The Users Watching Now, in memory: an Instance runs one server. Part of `AppContext`.
///
/// It tells everyone when a User appears, moves to another Media File or leaves. Nothing says that a
/// User stopped: they leave one minute after their last position, whether they closed the Player,
/// lost their connection or stopped casting.
#[derive(Clone, Debug)]
pub struct WatchingNow {
    watching: Arc<Mutex<Watching>>,
    changes: Changes,
    /// Ends the tasks that wait for Users to leave when the server stops
    shutdown: CancellationToken,
}

#[derive(Debug, Default)]
struct Watching {
    screens: HashMap<UserId, ReportingScreen>,
    /// How many times a User started a Media File, which numbers the next one
    start_count: u64,
}

/// The Screen a User watches on, as its reports tell.
#[derive(Clone, Copy, Debug)]
struct ReportingScreen {
    media_file_id: MediaFileId,
    /// Greater than that of the Users who started before. Unlike a time, no two are the same
    start_number: u64,
    last_report_at: Instant,
}

/// A User Watching Now, as the others see them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct UserWatchingNow {
    pub user: UserSummary,
    pub content: WatchingNowContent,
    /// The Media playing, in watching order: two for a file of two Episodes
    pub media: Vec<MediaNumbers>,
}

/// The Content that a User Watching Now plays, with its texts in one Locale.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct WatchingNowContent {
    pub id: ContentId,
    #[serde(flatten)]
    pub external_content_id: ExternalContentId,
    pub title: String,
    #[schema(required = true)]
    pub poster: Option<Image>,
}

impl WatchingNow {
    pub fn new(changes: Changes, shutdown: CancellationToken) -> Self {
        Self {
            watching: Arc::default(),
            changes,
            shutdown,
        }
    }

    /// Says that the User's Screen just saved a position in the Media File.
    pub(super) fn report(&self, user_id: UserId, media_file_id: MediaFileId) {
        let now = Instant::now();
        let is_new = {
            let mut watching = self.lock();
            if let Some(screen) = watching.screens.get_mut(&user_id)
                && screen.media_file_id == media_file_id
            {
                screen.last_report_at = now;
                return;
            }

            watching.start_count += 1;
            let screen = ReportingScreen {
                media_file_id,
                start_number: watching.start_count,
                last_report_at: now,
            };
            watching.screens.insert(user_id, screen).is_none()
        };

        self.publish_change();
        if is_new {
            tokio::spawn(self.clone().remove_once_silent(user_id, now + TIME_TO_STAY));
        }
    }

    /// Returns the Users Watching Now but this one, with the Media File each plays, the last to start
    /// first.
    fn list_others(&self, user_id: UserId) -> Vec<(UserId, MediaFileId)> {
        let mut others: Vec<(UserId, ReportingScreen)> = self
            .lock()
            .screens
            .iter()
            .filter(|(other_id, _)| **other_id != user_id)
            .map(|(other_id, screen)| (*other_id, *screen))
            .collect();
        others.sort_by_key(|(_, screen)| std::cmp::Reverse(screen.start_number));
        others
            .into_iter()
            .map(|(other_id, screen)| (other_id, screen.media_file_id))
            .collect()
    }

    /// Waits until the User's Screen has been silent for a minute, then removes them: at `leaves_at`,
    /// unless it reports again. Each User who appears has one such task, until they leave.
    async fn remove_once_silent(self, user_id: UserId, mut leaves_at: Instant) {
        loop {
            tokio::select! {
                () = self.shutdown.cancelled() => return,
                () = time::sleep_until(leaves_at) => {}
            }

            let mut watching = self.lock();
            let Some(screen) = watching.screens.get(&user_id) else {
                return;
            };
            leaves_at = screen.last_report_at + TIME_TO_STAY;
            if leaves_at <= Instant::now() {
                watching.screens.remove(&user_id);
                break;
            }
        }
        self.publish_change();
    }

    fn publish_change(&self) {
        self.changes
            .publish(Change::WatchingNow, Audience::Everyone);
    }

    /// Returns the Users, also after a panic: nothing leaves them half-changed.
    fn lock(&self) -> MutexGuard<'_, Watching> {
        self.watching.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Returns the other Users Watching Now, the last to start first, with their texts in the User's
/// Locale. It leaves out those deleted since, or whose Media File is gone.
#[tracing::instrument(skip_all)]
pub async fn list_watching_now(
    context: &AppContext,
    user: &CurrentUser,
) -> anyhow::Result<Vec<UserWatchingNow>> {
    let (user_ids, media_file_ids): (Vec<UserId>, Vec<MediaFileId>) = context
        .watching_now
        .list_others(user.id)
        .into_iter()
        .unzip();
    if user_ids.is_empty() {
        return Ok(Vec::new());
    }

    let rows = sqlx::query!(
        r#"
        SELECT u.id AS user_id, u.username, u.profile_picture_id, c.id AS content_id,
            c.content_type, c.main_external_id, l.title, l.poster,
            playing.media AS "media!: Json<Vec<MediaNumbers>>"
        FROM unnest($1::uuid[], $2::uuid[]) WITH ORDINALITY AS w (user_id, media_file_id, place)
        JOIN users u ON u.id = w.user_id
        CROSS JOIN LATERAL (
            SELECT m.content_id,
                json_agg(json_build_object(
                    'group_number', m.group_number, 'number_in_group', m.number_in_group
                ) ORDER BY o.watching_order) AS media
            FROM (
                -- A file can hold several Parts of a Media
                SELECT DISTINCT p.media_id
                FROM media_file_parts f
                JOIN media_parts p ON p.id = f.media_part_id
                WHERE f.media_file_id = w.media_file_id
            ) held
            JOIN media m ON m.id = held.media_id
            JOIN media_in_watching_order o ON o.media_id = m.id
            GROUP BY m.content_id
        ) playing
        JOIN contents c ON c.id = playing.content_id
        JOIN content_localizations l ON l.content_id = c.id AND l.locale = $3
        ORDER BY w.place
        "#,
        &user_ids as &[UserId],
        &media_file_ids as &[MediaFileId],
        user.preferences.locale as Locale,
    )
    .with_operation("SELECT", "users")
    .fetch_all(&context.db)
    .await
    .context("failed to read who is Watching Now")?;

    let users = rows.into_iter().map(|row| {
        Ok(UserWatchingNow {
            user: UserSummary {
                id: row.user_id,
                username: row.username,
                profile_picture_id: row.profile_picture_id,
            },
            content: WatchingNowContent {
                id: row.content_id,
                external_content_id: ExternalContentId::from_saved(
                    row.content_type,
                    &row.main_external_id,
                )?,
                title: row.title,
                poster: row.poster.map(|Json(poster)| poster),
            },
            media: row.media.0,
        })
    });
    users.collect()
}
