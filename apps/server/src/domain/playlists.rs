//! Playlists: Users keep Content in Playlists, and share them with other Users, who can view them,
//! or edit them too.
//!
//! A Playlist has one owner, in its row, and a Playlist Access for each User it's shared with. Every
//! function reads what the User is allowed to do with the Playlist first, then acts. Playlist Items
//! get `UUIDv7` IDs, which sort them in the order they were added, so a page starts after the last
//! item of the page before it, even once that item is removed.
//!
//! Each User starts with To Watch, a Playlist without a name, which the apps name in the User's
//! language: the server holds no interface text.
//!
//! A rare race is accepted rather than prevented with row locks: a User whose access changes in the
//! moment between its check and their change of the Playlist's Contents still makes that change.
//! Sharing locks the Playlist, so that two shares at once each replace the whole set in turn.

use std::{
    collections::HashMap,
    fmt::{self, Display, Formatter},
};

use anyhow::Context;
use jiff::{Timestamp, civil::Date};
use serde::{Deserialize, Serialize};
use sqlx::types::Json;
use sqlx_otel::QueryAnnotateExt;
use tracing::Level;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    db::{Pool, Transaction},
    domain::{
        accounts::{
            preferences::Locale,
            users::{UserId, UserSummary},
        },
        contents::{ContentId, ContentType, ExternalContentId, Image, metadata::MetadataProvider},
    },
};

/// The most Contents a page of a Playlist holds
const PAGE_SIZE: usize = 40;

/// The unique ID of a Playlist.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(transparent)]
pub struct PlaylistId(Uuid);

impl Display for PlaylistId {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// The unique ID of a Playlist Item. A `UUIDv7`, so IDs sort in the order Contents were added.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(transparent)]
pub struct PlaylistItemId(Uuid);

/// A Playlist's name: 1 to 30 characters, without the spaces around it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaylistName(String);

impl PlaylistName {
    pub const MAX_LENGTH: usize = 30;

    /// Trims the name and checks it follows the rules.
    pub fn parse(name: &str) -> Result<Self, ParsePlaylistNameError> {
        let name = name.trim();
        let length = name.chars().count();
        if length == 0 {
            return Err(ParsePlaylistNameError::Empty);
        }
        if length > Self::MAX_LENGTH {
            return Err(ParsePlaylistNameError::TooLong {
                max: Self::MAX_LENGTH,
            });
        }
        Ok(Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The reason a text can't be a Playlist's name.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ParsePlaylistNameError {
    /// Nothing but spaces
    #[error("the name is empty")]
    Empty,
    #[error("the name is longer than {max} characters")]
    TooLong { max: usize },
}

/// What a User a Playlist is shared with can do: View it, or Edit it to also add and remove
/// Content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "playlist_access", rename_all = "snake_case")]
pub enum PlaylistAccess {
    View,
    Edit,
}

/// A User a Playlist is shared with, and their Playlist Access.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct PlaylistShare {
    pub user: UserSummary,
    pub access: PlaylistAccess,
}

/// The number of a Playlist's Contents of one Content Type.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ContentTypeCount {
    pub content_type: ContentType,
    pub count: i64,
}

/// A Playlist, as the Playlists page lists it and its header shows it, with its poster in one
/// Locale.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct Playlist {
    pub id: PlaylistId,
    /// None for To Watch, which the apps name in the User's language
    #[schema(required = true)]
    pub name: Option<String>,
    /// Whether it's the To Watch its owner started with
    pub is_to_watch: bool,
    pub owner: UserSummary,
    /// By Username; none while it's private
    pub shared_with: Vec<PlaylistShare>,
    /// The poster of its last added Content, or None while it's empty or that Content has none
    #[schema(required = true)]
    pub poster: Option<Image>,
    /// The number of its Contents of each Content Type it holds, in the Content Types' order
    pub content_counts: Vec<ContentTypeCount>,
    /// Whether it's Shared Unseen for the User; never for its owner
    pub is_shared_unseen: bool,
}

/// The Playlists a User sees.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, ToSchema)]
pub struct MyPlaylists {
    /// Those they own, the oldest first
    pub owned: Vec<Playlist>,
    /// Those shared with them, the last shared first
    pub shared: Vec<Playlist>,
}

/// A Playlist that somebody else shared with a User, with its poster in one Locale.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct SharedPlaylist {
    pub id: PlaylistId,
    /// None for To Watch, which the apps name in the User's language
    #[schema(required = true)]
    pub name: Option<String>,
    pub owner: UserSummary,
    /// The poster of its last added Content, or None while it's empty or that Content has none
    #[schema(required = true)]
    pub poster: Option<Image>,
    /// The number of its Contents of each Content Type it holds, in the Content Types' order
    pub content_counts: Vec<ContentTypeCount>,
    /// When it was shared with the User
    #[schema(value_type = String, format = DateTime)]
    pub shared_at: Timestamp,
}

/// The Content of a Playlist Item, with its texts in one Locale.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct PlaylistContent {
    pub id: ContentId,
    #[serde(flatten)]
    pub external_content_id: ExternalContentId,
    pub title: String,
    #[schema(required = true)]
    pub poster: Option<Image>,
    /// The day it came out, first aired or takes place
    #[schema(value_type = Option<String>, format = Date, required = true)]
    pub release_date: Option<Date>,
}

/// A Content in a Playlist, with who added it and when.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct PlaylistItem {
    pub id: PlaylistItemId,
    pub content: PlaylistContent,
    /// None once the User is deleted
    #[schema(required = true)]
    pub added_by: Option<UserSummary>,
    #[schema(value_type = String, format = DateTime)]
    pub added_at: Timestamp,
}

/// A page of a Playlist's Contents, the last added first: 40 at most.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct PlaylistItemsPage {
    pub items: Vec<PlaylistItem>,
    /// The `after` of the next page, which is this page's last item, or null on the last page
    #[schema(required = true)]
    pub next_after: Option<PlaylistItemId>,
}

/// A search result that a Playlist holds, with its ID in WatchClub, which removing it takes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct HeldContent {
    #[serde(flatten)]
    pub external_content_id: ExternalContentId,
    pub content_id: ContentId,
}

/// A User, and their Playlist Access to a Playlist, if any.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct UserAccess {
    pub user: UserSummary,
    /// None when the Playlist isn't shared with them
    #[schema(required = true)]
    pub access: Option<PlaylistAccess>,
}

/// The reason a User can't see or change a Playlist.
#[derive(Debug, thiserror::Error)]
pub enum PlaylistAccessError {
    /// No such Playlist, or it isn't shared with the User
    #[error("no such Playlist")]
    NotFound,
    /// What the User is allowed to do with it doesn't include this, such as adding Content with
    /// View access, or renaming To Watch
    #[error("the User isn't allowed to do this to the Playlist")]
    NotAllowed,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// The reason a Content wasn't added to a Playlist.
#[derive(Debug, thiserror::Error)]
pub enum AddToPlaylistError {
    /// No such Playlist, or it isn't shared with the User
    #[error("no such Playlist")]
    PlaylistNotFound,
    /// The User only has View access
    #[error("the User can't add Content to the Playlist")]
    NotAllowed,
    #[error("no such Content")]
    ContentNotFound,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

impl From<PlaylistAccessError> for AddToPlaylistError {
    fn from(error: PlaylistAccessError) -> Self {
        match error {
            PlaylistAccessError::NotFound => Self::PlaylistNotFound,
            PlaylistAccessError::NotAllowed => Self::NotAllowed,
            PlaylistAccessError::Internal(error) => Self::Internal(error),
        }
    }
}

/// The reason a Playlist wasn't shared.
#[derive(Debug, thiserror::Error)]
pub enum SharePlaylistError {
    /// No such Playlist, or it isn't shared with the User
    #[error("no such Playlist")]
    PlaylistNotFound,
    /// The User doesn't own it
    #[error("only the owner shares a Playlist")]
    NotAllowed,
    #[error("a User to share the Playlist with doesn't exist")]
    UnknownUser,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

impl From<PlaylistAccessError> for SharePlaylistError {
    fn from(error: PlaylistAccessError) -> Self {
        match error {
            PlaylistAccessError::NotFound => Self::PlaylistNotFound,
            PlaylistAccessError::NotAllowed => Self::NotAllowed,
            PlaylistAccessError::Internal(error) => Self::Internal(error),
        }
    }
}

/// What a User is allowed to do with a Playlist, from the least to the most: each allows what the
/// ones before it do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Allowed {
    /// See it, with View access
    View,
    /// Also add and remove Content, with Edit access
    Edit,
    /// Also rename, share and delete it, as its owner
    Own,
}

/// Returns the Playlists the User owns and those shared with them, with their posters in the
/// Locale.
#[tracing::instrument(skip_all)]
pub async fn list_for_user(
    db: &Pool,
    user_id: UserId,
    locale: Locale,
) -> anyhow::Result<MyPlaylists> {
    let rows = sqlx::query!(
        r#"
        WITH visible AS (
            SELECT p.id, p.name, p.is_to_watch, p.owner_id, p.inserted_at AS listed_at,
                false AS is_shared_unseen
            FROM playlists p
            WHERE p.owner_id = $1
            UNION ALL
            -- Listed by when they were shared with the User
            SELECT p.id, p.name, p.is_to_watch, p.owner_id, a.inserted_at, a.is_shared_unseen
            FROM playlist_accesses a
            JOIN playlists p ON p.id = a.playlist_id
            WHERE a.user_id = $1
        )
        SELECT v.id AS "id!: PlaylistId", v.name, v.is_to_watch AS "is_to_watch!",
            v.is_shared_unseen AS "is_shared_unseen!", owner.id AS owner_id,
            owner.username AS owner_username, owner.profile_picture_id AS owner_picture_id,
            shares.list AS "shared_with!: Json<Vec<PlaylistShare>>",
            counts.list AS "content_counts!: Json<Vec<ContentTypeCount>>",
            latest.poster AS "poster?: Json<Image>"
        FROM visible v
        JOIN users owner ON owner.id = v.owner_id
        CROSS JOIN LATERAL (
            SELECT coalesce(
                json_agg(json_build_object(
                    'user', json_build_object(
                        'id', u.id, 'username', u.username, 'profile_picture_id', u.profile_picture_id
                    ),
                    'access', a.access
                ) ORDER BY u.username),
                '[]'
            ) AS list
            FROM playlist_accesses a
            JOIN users u ON u.id = a.user_id
            WHERE a.playlist_id = v.id
        ) shares
        CROSS JOIN LATERAL (
            SELECT coalesce(
                json_agg(json_build_object('content_type', content_type, 'count', count)
                    ORDER BY content_type),
                '[]'
            ) AS list
            FROM (
                SELECT c.content_type, count(*) AS count
                FROM playlist_items i
                JOIN contents c ON c.id = i.content_id
                WHERE i.playlist_id = v.id
                GROUP BY c.content_type
            ) by_type
        ) counts
        LEFT JOIN LATERAL (
            SELECT l.poster
            FROM playlist_items i
            JOIN content_localizations l ON l.content_id = i.content_id AND l.locale = $2
            WHERE i.playlist_id = v.id
            ORDER BY i.id DESC
            LIMIT 1
        ) latest ON true
        -- The User's own the oldest first, then those shared with them the last shared first
        ORDER BY v.owner_id <> $1,
            CASE WHEN v.owner_id = $1 THEN v.listed_at END,
            v.listed_at DESC,
            v.id
        "#,
        user_id as UserId,
        locale as Locale,
    )
    .with_operation("SELECT", "playlists")
    .fetch_all(db)
    .await
    .context("failed to list a User's Playlists")?;

    let mut my_playlists = MyPlaylists::default();
    for row in rows {
        let is_owned = row.owner_id == user_id;
        let playlist = Playlist {
            id: row.id,
            name: row.name,
            is_to_watch: row.is_to_watch,
            owner: UserSummary {
                id: row.owner_id,
                username: row.owner_username,
                profile_picture_id: row.owner_picture_id,
            },
            shared_with: row.shared_with.0,
            poster: row.poster.map(|Json(poster)| poster),
            content_counts: row.content_counts.0,
            is_shared_unseen: row.is_shared_unseen,
        };
        if is_owned {
            my_playlists.owned.push(playlist);
        } else {
            my_playlists.shared.push(playlist);
        }
    }
    Ok(my_playlists)
}

/// Returns the Playlists last shared with the User, the newest first, with their posters in the
/// Locale.
#[tracing::instrument(skip_all)]
pub async fn latest_shared_playlists(
    db: &Pool,
    user_id: UserId,
    locale: Locale,
    limit: u32,
) -> anyhow::Result<Vec<SharedPlaylist>> {
    // The counts and the poster are the same as in `list_for_user`
    let rows = sqlx::query!(
        r#"
        WITH last_shared AS (
            SELECT playlist_id, inserted_at AS shared_at
            FROM playlist_accesses
            WHERE user_id = $1
            ORDER BY inserted_at DESC, playlist_id
            LIMIT $3
        )
        SELECT p.id, p.name, owner.id AS owner_id, owner.username AS owner_username,
            owner.profile_picture_id AS owner_picture_id, s.shared_at,
            counts.list AS "content_counts!: Json<Vec<ContentTypeCount>>",
            latest.poster AS "poster?: Json<Image>"
        FROM last_shared s
        JOIN playlists p ON p.id = s.playlist_id
        JOIN users owner ON owner.id = p.owner_id
        CROSS JOIN LATERAL (
            SELECT coalesce(
                json_agg(json_build_object('content_type', content_type, 'count', count)
                    ORDER BY content_type),
                '[]'
            ) AS list
            FROM (
                SELECT c.content_type, count(*) AS count
                FROM playlist_items i
                JOIN contents c ON c.id = i.content_id
                WHERE i.playlist_id = p.id
                GROUP BY c.content_type
            ) by_type
        ) counts
        LEFT JOIN LATERAL (
            SELECT l.poster
            FROM playlist_items i
            JOIN content_localizations l ON l.content_id = i.content_id AND l.locale = $2
            WHERE i.playlist_id = p.id
            ORDER BY i.id DESC
            LIMIT 1
        ) latest ON true
        ORDER BY s.shared_at DESC, p.id
        "#,
        user_id as UserId,
        locale as Locale,
        i64::from(limit),
    )
    .with_operation("SELECT", "playlist_accesses")
    .fetch_all(db)
    .await
    .context("failed to list the Playlists last shared with a User")?;

    let shared_playlists = rows
        .into_iter()
        .map(|row| SharedPlaylist {
            id: row.id,
            name: row.name,
            owner: UserSummary {
                id: row.owner_id,
                username: row.owner_username,
                profile_picture_id: row.owner_picture_id,
            },
            poster: row.poster.map(|Json(poster)| poster),
            content_counts: row.content_counts.0,
            shared_at: row.shared_at.to_jiff(),
        })
        .collect();
    Ok(shared_playlists)
}

/// Creates an empty, private Playlist that the User owns.
#[tracing::instrument(skip_all)]
pub async fn create(db: &Pool, owner_id: UserId, name: PlaylistName) -> anyhow::Result<PlaylistId> {
    let playlist_id = sqlx::query_scalar!(
        "INSERT INTO playlists (owner_id, name) VALUES ($1, $2) RETURNING id",
        owner_id as UserId,
        name.as_str(),
    )
    .with_operation("INSERT", "playlists")
    .fetch_one(db)
    .await
    .context("failed to create a Playlist")?;
    Ok(playlist_id)
}

/// Creates the User's To Watch Playlist, in the transaction that creates the User.
pub(crate) async fn create_to_watch(
    transaction: &mut Transaction,
    owner_id: UserId,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO playlists (owner_id, is_to_watch) VALUES ($1, true)",
        owner_id as UserId,
    )
    .with_operation("INSERT", "playlists")
    .execute(&mut *transaction)
    .await?;
    Ok(())
}

/// Renames the Playlist, if the User owns it and it isn't To Watch.
#[tracing::instrument(skip_all, fields(playlist.id = %playlist_id))]
pub async fn rename(
    db: &Pool,
    user_id: UserId,
    playlist_id: PlaylistId,
    name: PlaylistName,
) -> Result<(), PlaylistAccessError> {
    check_allowed(db, user_id, playlist_id, Allowed::Own).await?;

    // To Watch has no name, which the check of its row keeps
    let renamed = sqlx::query!(
        "UPDATE playlists SET name = $2 WHERE id = $1",
        playlist_id as PlaylistId,
        name.as_str(),
    )
    .with_operation("UPDATE", "playlists")
    .execute(db)
    .await;
    match renamed {
        Err(sqlx::Error::Database(error))
            if error.constraint() == Some("playlists_named_unless_to_watch") =>
        {
            Err(PlaylistAccessError::NotAllowed)
        }
        Ok(result) if result.rows_affected() == 0 => Err(PlaylistAccessError::NotFound),
        other => {
            other.context("failed to rename a Playlist")?;
            Ok(())
        }
    }
}

/// Deletes the Playlist, if the User owns it, for the Users it's shared with too.
#[tracing::instrument(skip_all, fields(playlist.id = %playlist_id))]
pub async fn delete(
    db: &Pool,
    user_id: UserId,
    playlist_id: PlaylistId,
) -> Result<(), PlaylistAccessError> {
    check_allowed(db, user_id, playlist_id, Allowed::Own).await?;

    sqlx::query!(
        "DELETE FROM playlists WHERE id = $1",
        playlist_id as PlaylistId,
    )
    .with_operation("DELETE", "playlists")
    .execute(db)
    .await
    .context("failed to delete a Playlist")?;

    tracing::event!(
        name: "playlists.deleted",
        Level::INFO,
        playlist.id = %playlist_id,
        "deleted a Playlist",
    );
    Ok(())
}

/// Returns the page of the Playlist's Contents after the item `after`, the last added first, or
/// from the last added, with their texts in the Locale, if the User can see it.
#[tracing::instrument(skip_all, fields(playlist.id = %playlist_id))]
pub async fn list_items(
    db: &Pool,
    user_id: UserId,
    playlist_id: PlaylistId,
    after: Option<PlaylistItemId>,
    locale: Locale,
) -> Result<PlaylistItemsPage, PlaylistAccessError> {
    check_allowed(db, user_id, playlist_id, Allowed::View).await?;

    // One more than a page, which tells whether there's a next page
    let limit = i64::try_from(PAGE_SIZE + 1).expect("a page's size fits in an i64");
    let rows = sqlx::query!(
        r#"
        SELECT i.id, i.inserted_at, c.id AS content_id, c.content_type, c.main_external_id,
            l.title, l.poster, c.release_date, i.added_by_id,
            u.username AS "added_by_username?", u.profile_picture_id AS "added_by_picture_id?"
        FROM playlist_items i
        JOIN contents c ON c.id = i.content_id
        JOIN content_localizations l ON l.content_id = c.id AND l.locale = $3
        LEFT JOIN users u ON u.id = i.added_by_id
        WHERE i.playlist_id = $1 AND ($2::uuid IS NULL OR i.id < $2)
        ORDER BY i.id DESC
        LIMIT $4
        "#,
        playlist_id as PlaylistId,
        after as Option<PlaylistItemId>,
        locale as Locale,
        limit,
    )
    .with_operation("SELECT", "playlist_items")
    .fetch_all(db)
    .await
    .context("failed to read a page of a Playlist")?;

    let has_next_page = rows.len() > PAGE_SIZE;
    let items = rows
        .into_iter()
        .take(PAGE_SIZE)
        .map(|row| {
            Ok(PlaylistItem {
                id: row.id,
                content: PlaylistContent {
                    id: row.content_id,
                    external_content_id: ExternalContentId::from_saved(
                        row.content_type,
                        &row.main_external_id,
                    )?,
                    title: row.title,
                    poster: row.poster.map(|Json(poster)| poster),
                    release_date: row.release_date.map(jiff_sqlx::Date::to_jiff),
                },
                added_by: row
                    .added_by_id
                    .zip(row.added_by_username)
                    .map(|(id, username)| UserSummary {
                        id,
                        username,
                        profile_picture_id: row.added_by_picture_id,
                    }),
                added_at: row.inserted_at.to_jiff(),
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;

    let next_after = if has_next_page {
        items.last().map(|item| item.id)
    } else {
        None
    };
    Ok(PlaylistItemsPage { items, next_after })
}

/// Adds the Content to the Playlist, if the User owns it or can Edit it. Does nothing when the
/// Playlist holds it already.
#[tracing::instrument(skip_all, fields(playlist.id = %playlist_id, content.id = %content_id))]
pub async fn add_content(
    db: &Pool,
    user_id: UserId,
    playlist_id: PlaylistId,
    content_id: ContentId,
) -> Result<(), AddToPlaylistError> {
    check_allowed(db, user_id, playlist_id, Allowed::Edit).await?;

    // The foreign keys reject an unknown Content, or a Playlist deleted meanwhile, rather than
    // reading them first
    let inserted = sqlx::query!(
        r#"
        INSERT INTO playlist_items (playlist_id, content_id, added_by_id)
        VALUES ($1, $2, $3)
        ON CONFLICT (playlist_id, content_id) DO NOTHING
        "#,
        playlist_id as PlaylistId,
        content_id as ContentId,
        user_id as UserId,
    )
    .with_operation("INSERT", "playlist_items")
    .execute(db)
    .await;
    match inserted {
        Err(sqlx::Error::Database(error))
            if error.constraint() == Some("playlist_items_content_id_fkey") =>
        {
            Err(AddToPlaylistError::ContentNotFound)
        }
        Err(sqlx::Error::Database(error))
            if error.constraint() == Some("playlist_items_playlist_id_fkey") =>
        {
            Err(AddToPlaylistError::PlaylistNotFound)
        }
        other => {
            other.context("failed to add a Content to a Playlist")?;
            Ok(())
        }
    }
}

/// Removes the Content from the Playlist, if the User owns it or can Edit it. Does nothing when
/// the Playlist doesn't hold it.
#[tracing::instrument(skip_all, fields(playlist.id = %playlist_id, content.id = %content_id))]
pub async fn remove_content(
    db: &Pool,
    user_id: UserId,
    playlist_id: PlaylistId,
    content_id: ContentId,
) -> Result<(), PlaylistAccessError> {
    check_allowed(db, user_id, playlist_id, Allowed::Edit).await?;

    sqlx::query!(
        "DELETE FROM playlist_items WHERE playlist_id = $1 AND content_id = $2",
        playlist_id as PlaylistId,
        content_id as ContentId,
    )
    .with_operation("DELETE", "playlist_items")
    .execute(db)
    .await
    .context("failed to remove a Content from a Playlist")?;
    Ok(())
}

/// Returns those of the search results that the Playlist holds, if the User can see it.
#[tracing::instrument(skip_all, fields(playlist.id = %playlist_id))]
pub async fn held_contents(
    db: &Pool,
    user_id: UserId,
    playlist_id: PlaylistId,
    external_content_ids: &[ExternalContentId],
) -> Result<Vec<HeldContent>, PlaylistAccessError> {
    check_allowed(db, user_id, playlist_id, Allowed::View).await?;

    // The Metadata Provider too, so that the search uses the unique index of the External IDs
    let content_types: Vec<ContentType> = external_content_ids
        .iter()
        .map(ExternalContentId::content_type)
        .collect();
    let metadata_providers: Vec<MetadataProvider> = content_types
        .iter()
        .map(|content_type| content_type.metadata_provider())
        .collect();
    let external_ids: Vec<String> = external_content_ids
        .iter()
        .map(ExternalContentId::external_id)
        .collect();
    let rows = sqlx::query!(
        r#"
        SELECT c.id, c.content_type, c.main_external_id
        FROM unnest($2::content_type[], $3::metadata_provider[], $4::text[])
            AS asked (content_type, metadata_provider, external_id)
        JOIN contents c ON c.content_type = asked.content_type
            AND c.metadata_provider = asked.metadata_provider
            AND c.main_external_id = asked.external_id
        WHERE EXISTS (
            SELECT FROM playlist_items i WHERE i.playlist_id = $1 AND i.content_id = c.id
        )
        "#,
        playlist_id as PlaylistId,
        &content_types as &[ContentType],
        &metadata_providers as &[MetadataProvider],
        &external_ids,
    )
    .with_operation("SELECT", "contents")
    .fetch_all(db)
    .await
    .context("failed to find the search results a Playlist holds")?;

    let held = rows
        .into_iter()
        .map(|row| {
            Ok(HeldContent {
                external_content_id: ExternalContentId::from_saved(
                    row.content_type,
                    &row.main_external_id,
                )?,
                content_id: row.id,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    Ok(held)
}

/// Returns the IDs of the User's Playlists, owned or shared with them, that hold the Content.
#[tracing::instrument(skip_all, fields(content.id = %content_id))]
pub async fn holding(
    db: &Pool,
    user_id: UserId,
    content_id: ContentId,
) -> anyhow::Result<Vec<PlaylistId>> {
    let playlist_ids = sqlx::query_scalar!(
        r#"
        SELECT p.id
        FROM playlist_items i
        JOIN playlists p ON p.id = i.playlist_id
        WHERE i.content_id = $2
            AND (
                p.owner_id = $1
                OR EXISTS (
                    SELECT FROM playlist_accesses a WHERE a.playlist_id = p.id AND a.user_id = $1
                )
            )
        "#,
        user_id as UserId,
        content_id as ContentId,
    )
    .with_operation("SELECT", "playlist_items")
    .fetch_all(db)
    .await
    .context("failed to find a User's Playlists that hold a Content")?;
    Ok(playlist_ids)
}

/// Returns every other User, with their Playlist Access to the Playlist, if the User owns it: those
/// with access first, then by Username.
#[tracing::instrument(skip_all, fields(playlist.id = %playlist_id))]
pub async fn list_access(
    db: &Pool,
    user_id: UserId,
    playlist_id: PlaylistId,
) -> Result<Vec<UserAccess>, PlaylistAccessError> {
    check_allowed(db, user_id, playlist_id, Allowed::Own).await?;

    let rows = sqlx::query!(
        r#"
        SELECT u.id, u.username, u.profile_picture_id, a.access AS "access?"
        FROM users u
        LEFT JOIN playlist_accesses a ON a.playlist_id = $1 AND a.user_id = u.id
        WHERE u.id <> $2
        ORDER BY a.access IS NULL, u.username
        "#,
        playlist_id as PlaylistId,
        user_id as UserId,
    )
    .with_operation("SELECT", "users")
    .fetch_all(db)
    .await
    .context("failed to list the Users a Playlist can be shared with")?;

    Ok(rows
        .into_iter()
        .map(|row| UserAccess {
            user: UserSummary {
                id: row.id,
                username: row.username,
                profile_picture_id: row.profile_picture_id,
            },
            access: row.access,
        })
        .collect())
}

/// Shares the Playlist, if the User owns it, with exactly these Users: the others lose their
/// access. It's Shared Unseen for those who didn't have access, and a change of access keeps it as
/// it was. A User given twice gets their last access, and the owner among them counts for nothing.
#[tracing::instrument(skip_all, fields(playlist.id = %playlist_id))]
pub async fn share(
    db: &Pool,
    user_id: UserId,
    playlist_id: PlaylistId,
    accesses: impl IntoIterator<Item = (UserId, PlaylistAccess)>,
) -> Result<(), SharePlaylistError> {
    check_allowed(db, user_id, playlist_id, Allowed::Own).await?;

    let accesses: HashMap<UserId, PlaylistAccess> = accesses
        .into_iter()
        .filter(|(shared_with_id, _)| *shared_with_id != user_id)
        .collect();
    let (user_ids, levels): (Vec<UserId>, Vec<PlaylistAccess>) = accesses.into_iter().unzip();

    let mut transaction = db.begin().await.context("failed to start a transaction")?;
    // Until the commit, so that another share waits for this one rather than mixing with it
    let locked = sqlx::query!(
        "SELECT FROM playlists WHERE id = $1 FOR UPDATE",
        playlist_id as PlaylistId,
    )
    .with_operation("SELECT", "playlists")
    .fetch_optional(&mut transaction)
    .await
    .context("failed to lock a Playlist")?;
    if locked.is_none() {
        return Err(SharePlaylistError::PlaylistNotFound);
    }

    sqlx::query!(
        "DELETE FROM playlist_accesses WHERE playlist_id = $1 AND NOT (user_id = ANY($2))",
        playlist_id as PlaylistId,
        &user_ids as &[UserId],
    )
    .with_operation("DELETE", "playlist_accesses")
    .execute(&mut transaction)
    .await
    .context("failed to take away a Playlist Access")?;

    // The foreign key rejects an unknown User
    let shared = sqlx::query!(
        r#"
        INSERT INTO playlist_accesses (playlist_id, user_id, access)
        SELECT $1, user_id, access
        FROM unnest($2::uuid[], $3::playlist_access[]) AS shared (user_id, access)
        ON CONFLICT (playlist_id, user_id) DO UPDATE SET access = excluded.access
        "#,
        playlist_id as PlaylistId,
        &user_ids as &[UserId],
        &levels as &[PlaylistAccess],
    )
    .with_operation("INSERT", "playlist_accesses")
    .execute(&mut transaction)
    .await;
    match shared {
        Err(sqlx::Error::Database(error))
            if error.constraint() == Some("playlist_accesses_user_id_fkey") =>
        {
            return Err(SharePlaylistError::UnknownUser);
        }
        other => other.context("failed to give a Playlist Access")?,
    };

    transaction
        .commit()
        .await
        .context("failed to share a Playlist")?;

    tracing::event!(
        name: "playlists.shared",
        Level::INFO,
        playlist.id = %playlist_id,
        user.count = user_ids.len(),
        "shared a Playlist",
    );
    Ok(())
}

/// Returns the number of the User's Shared Unseen Playlists, which the link to Playlists shows.
#[tracing::instrument(skip_all)]
pub async fn count_shared_unseen(db: &Pool, user_id: UserId) -> anyhow::Result<i64> {
    let count = sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "count!"
        FROM playlist_accesses
        WHERE user_id = $1 AND is_shared_unseen
        "#,
        user_id as UserId,
    )
    .with_operation("SELECT", "playlist_accesses")
    .fetch_one(db)
    .await
    .context("failed to count a User's Shared Unseen Playlists")?;
    Ok(count)
}

/// Saves that the User saw the Playlists shared with them, which are no longer Shared Unseen.
#[tracing::instrument(skip_all)]
pub async fn mark_shared_seen(db: &Pool, user_id: UserId) -> anyhow::Result<()> {
    sqlx::query!(
        r#"
        UPDATE playlist_accesses
        SET is_shared_unseen = false
        WHERE user_id = $1 AND is_shared_unseen
        "#,
        user_id as UserId,
    )
    .with_operation("UPDATE", "playlist_accesses")
    .execute(db)
    .await
    .context("failed to save that a User saw the Playlists shared with them")?;
    Ok(())
}

/// Checks that the User is allowed to do at least `needed` with the Playlist: `NotFound` when it
/// isn't theirs nor shared with them, as for an unknown ID, and `NotAllowed` when they're allowed
/// less.
async fn check_allowed(
    db: &Pool,
    user_id: UserId,
    playlist_id: PlaylistId,
    needed: Allowed,
) -> Result<(), PlaylistAccessError> {
    let row = sqlx::query!(
        r#"
        SELECT p.owner_id = $2 AS "is_owner!", a.access AS "access?"
        FROM playlists p
        LEFT JOIN playlist_accesses a ON a.playlist_id = p.id AND a.user_id = $2
        WHERE p.id = $1
        "#,
        playlist_id as PlaylistId,
        user_id as UserId,
    )
    .with_operation("SELECT", "playlists")
    .fetch_optional(db)
    .await
    .context("failed to read what a User is allowed to do with a Playlist")?;

    let allowed = match row {
        Some(row) if row.is_owner => Allowed::Own,
        Some(row) => match row.access {
            Some(PlaylistAccess::Edit) => Allowed::Edit,
            Some(PlaylistAccess::View) => Allowed::View,
            None => return Err(PlaylistAccessError::NotFound),
        },
        None => return Err(PlaylistAccessError::NotFound),
    };
    if allowed < needed {
        return Err(PlaylistAccessError::NotAllowed);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playlist_name_is_trimmed() {
        assert_eq!(
            PlaylistName::parse("  Movie night \n").unwrap().as_str(),
            "Movie night"
        );
    }

    #[test]
    fn playlist_name_is_never_blank() {
        assert_eq!(
            PlaylistName::parse(" \n "),
            Err(ParsePlaylistNameError::Empty)
        );
    }

    #[test]
    fn playlist_name_has_up_to_30_characters() {
        assert!(PlaylistName::parse(&"é".repeat(30)).is_ok());
        assert_eq!(
            PlaylistName::parse(&"é".repeat(31)),
            Err(ParsePlaylistNameError::TooLong { max: 30 })
        );
    }
}
