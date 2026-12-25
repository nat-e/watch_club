//! Playlists, through `domain::playlists`: To Watch, the User's Playlists, their Contents, sharing
//! them, and what each User is allowed to do with them.

use sqlx::PgPool;
use watch_club::{
    db::Pool,
    domain::{
        accounts::{
            instance_administrator,
            preferences::Locale,
            users::{self, CurrentUser, Password, UserId, UserSummary, Username},
        },
        contents::{ContentId, ContentType, ExternalContentId, Image, ImageSource},
        playlists::{
            self, AddToPlaylistError, ContentTypeCount, MyPlaylists, Playlist, PlaylistAccess,
            PlaylistAccessError, PlaylistId, PlaylistName, PlaylistShare, SharePlaylistError,
        },
    },
};
use watch_club_test_macros::database_test;

use crate::support;

async fn create_playlist(db: &Pool, owner: &CurrentUser, name: &str) -> PlaylistId {
    playlists::create(db, owner.id, PlaylistName::parse(name).unwrap())
        .await
        .unwrap()
}

/// Gives the User their To Watch, as creating a User does, and returns its ID.
async fn create_to_watch(db: &Pool, owner: &CurrentUser) -> PlaylistId {
    sqlx::query_scalar!(
        "INSERT INTO playlists (owner_id, is_to_watch) VALUES ($1, true) RETURNING id",
        owner.id as UserId,
    )
    .fetch_one(db)
    .await
    .unwrap()
}

async fn add(db: &Pool, user: &CurrentUser, playlist_id: PlaylistId, content_id: ContentId) {
    playlists::add_content(db, user.id, playlist_id, content_id)
        .await
        .unwrap();
}

async fn share(
    db: &Pool,
    owner: &CurrentUser,
    playlist_id: PlaylistId,
    accesses: &[(&CurrentUser, PlaylistAccess)],
) {
    let accesses = accesses.iter().map(|(user, access)| (user.id, *access));
    playlists::share(db, owner.id, playlist_id, accesses)
        .await
        .unwrap();
}

async fn my_playlists(db: &Pool, user: &CurrentUser) -> MyPlaylists {
    playlists::list_for_user(db, user.id, Locale::EnUs)
        .await
        .unwrap()
}

/// Returns the Playlist from the User's Playlists, owned or shared with them.
async fn find(db: &Pool, user: &CurrentUser, playlist_id: PlaylistId) -> Playlist {
    let my_playlists = my_playlists(db, user).await;
    my_playlists
        .owned
        .into_iter()
        .chain(my_playlists.shared)
        .find(|playlist| playlist.id == playlist_id)
        .unwrap()
}

/// Returns the titles of the Playlist's first page, the last added first.
async fn titles(db: &Pool, user: &CurrentUser, playlist_id: PlaylistId) -> Vec<String> {
    playlists::list_items(db, user.id, playlist_id, None, Locale::EnUs)
        .await
        .unwrap()
        .items
        .into_iter()
        .map(|item| item.content.title)
        .collect()
}

async fn unseen_count(db: &Pool, user: &CurrentUser) -> i64 {
    playlists::count_shared_unseen(db, user.id).await.unwrap()
}

fn summary(user: &CurrentUser) -> UserSummary {
    UserSummary {
        id: user.id,
        username: user.username.clone(),
        profile_picture_id: user.profile_picture_id,
    }
}

async fn create_movie(db: &Pool, tmdb_id: &str, title: &str) -> ContentId {
    support::create_content(db, ContentType::Movie, tmdb_id, title, None).await
}

/// Gives the Content a poster in every Locale, at this URL, and returns it.
async fn give_poster(db: &Pool, content_id: ContentId, url: &str) -> Image {
    let poster = Image::new([ImageSource {
        url: url.to_owned(),
        width: 300,
        height: 450,
    }])
    .unwrap();
    sqlx::query!(
        "UPDATE content_localizations SET poster = $2 WHERE content_id = $1",
        content_id as ContentId,
        sqlx::types::Json(&poster) as _,
    )
    .execute(db)
    .await
    .unwrap();
    poster
}

mod to_watch {
    use super::*;

    #[database_test]
    async fn every_new_user_starts_with_to_watch(db: PgPool) {
        let db = watch_club::db::instrument(db);

        let (admin, _) = instance_administrator::create(
            &support::app_context(&db).await,
            Username::parse("admin").unwrap(),
            Password::parse(support::PASSWORD.into()).unwrap(),
            Locale::FrFr,
        )
        .await
        .unwrap();

        let my_playlists = my_playlists(&db, &admin).await;
        assert_eq!(my_playlists.owned.len(), 1);
        let to_watch = &my_playlists.owned[0];
        assert!(to_watch.is_to_watch);
        assert_eq!(to_watch.name, None);
        assert_eq!(to_watch.owner, summary(&admin));
        assert_eq!(to_watch.shared_with, vec![]);
        assert_eq!(to_watch.content_counts, vec![]);
    }

    #[database_test]
    async fn cant_be_renamed(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let to_watch_id = create_to_watch(&db, &ada).await;

        let renamed = playlists::rename(
            &db,
            ada.id,
            to_watch_id,
            PlaylistName::parse("Later").unwrap(),
        )
        .await;

        assert!(matches!(renamed, Err(PlaylistAccessError::NotAllowed)));
        assert_eq!(find(&db, &ada, to_watch_id).await.name, None);
    }

    #[database_test]
    async fn can_be_deleted_for_good(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let to_watch_id = create_to_watch(&db, &ada).await;

        playlists::delete(&db, ada.id, to_watch_id).await.unwrap();

        assert_eq!(my_playlists(&db, &ada).await.owned, vec![]);
    }

    #[database_test]
    async fn a_user_has_one_at_most(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        create_to_watch(&db, &ada).await;

        let second = sqlx::query!(
            "INSERT INTO playlists (owner_id, is_to_watch) VALUES ($1, true)",
            ada.id as UserId,
        )
        .execute(&db)
        .await;

        assert!(second.is_err());
    }
}

mod list_for_user {
    use super::*;

    #[database_test]
    async fn lists_the_users_own_the_oldest_first_then_the_last_shared_with_them_first(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let first = create_playlist(&db, &ada, "First").await;
        let second = create_playlist(&db, &ada, "Second").await;
        let shared_first = create_playlist(&db, &remy, "Remy's first").await;
        let shared_last = create_playlist(&db, &remy, "Remy's last").await;
        share(&db, &remy, shared_first, &[(&ada, PlaylistAccess::View)]).await;
        share(&db, &remy, shared_last, &[(&ada, PlaylistAccess::Edit)]).await;

        let my_playlists = my_playlists(&db, &ada).await;

        let owned: Vec<PlaylistId> = my_playlists.owned.iter().map(|p| p.id).collect();
        let shared: Vec<PlaylistId> = my_playlists.shared.iter().map(|p| p.id).collect();
        assert_eq!(owned, vec![first, second]);
        assert_eq!(shared, vec![shared_last, shared_first]);
        assert_eq!(my_playlists.shared[0].owner, summary(&remy));
        assert_eq!(my_playlists.shared[0].name.as_deref(), Some("Remy's last"));
    }

    #[database_test]
    async fn shows_who_has_access_by_username_and_counts_by_content_type(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let bob = support::create_user(&db, "bob").await;
        let playlist_id = create_playlist(&db, &ada, "Weekend").await;
        share(
            &db,
            &ada,
            playlist_id,
            &[(&remy, PlaylistAccess::View), (&bob, PlaylistAccess::Edit)],
        )
        .await;
        let adelie = create_movie(&db, "9000001", "Adélie").await;
        let paper_comet = create_movie(&db, "9000003", "The Paper Comet").await;
        let show = support::create_content(
            &db,
            ContentType::TvShow,
            "9000005",
            "Kingdom of Kettles",
            None,
        )
        .await;
        add(&db, &ada, playlist_id, adelie).await;
        add(&db, &ada, playlist_id, show).await;
        add(&db, &bob, playlist_id, paper_comet).await;

        let playlist = find(&db, &remy, playlist_id).await;

        assert_eq!(
            playlist.shared_with,
            vec![
                PlaylistShare {
                    user: summary(&bob),
                    access: PlaylistAccess::Edit,
                },
                PlaylistShare {
                    user: summary(&remy),
                    access: PlaylistAccess::View,
                },
            ]
        );
        assert_eq!(
            playlist.content_counts,
            vec![
                ContentTypeCount {
                    content_type: ContentType::Movie,
                    count: 2,
                },
                ContentTypeCount {
                    content_type: ContentType::TvShow,
                    count: 1,
                },
            ]
        );
    }

    #[database_test]
    async fn shows_the_poster_of_the_last_added_content(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let playlist_id = create_playlist(&db, &ada, "Weekend").await;
        let adelie = create_movie(&db, "9000001", "Adélie").await;
        let paper_comet = create_movie(&db, "9000003", "The Paper Comet").await;
        let adelie_poster = give_poster(&db, adelie, "https://image.tmdb.org/adelie.jpg").await;
        let paper_comet_poster =
            give_poster(&db, paper_comet, "https://image.tmdb.org/paper-comet.jpg").await;
        add(&db, &ada, playlist_id, adelie).await;
        add(&db, &ada, playlist_id, paper_comet).await;
        assert_eq!(
            find(&db, &ada, playlist_id).await.poster,
            Some(paper_comet_poster)
        );

        playlists::remove_content(&db, ada.id, playlist_id, paper_comet)
            .await
            .unwrap();

        assert_eq!(
            find(&db, &ada, playlist_id).await.poster,
            Some(adelie_poster)
        );
    }

    #[database_test]
    async fn a_private_playlist_shows_only_to_its_owner(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        create_playlist(&db, &ada, "Mine").await;

        let remys = my_playlists(&db, &remy).await;

        assert_eq!(remys.owned, vec![]);
        assert_eq!(remys.shared, vec![]);
    }
}

mod items {
    use super::*;

    #[database_test]
    async fn lists_the_last_added_first_with_who_added_them(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let playlist_id = create_playlist(&db, &ada, "Weekend").await;
        share(&db, &ada, playlist_id, &[(&remy, PlaylistAccess::Edit)]).await;
        let adelie = create_movie(&db, "9000001", "Adélie").await;
        let paper_comet = create_movie(&db, "9000003", "The Paper Comet").await;
        add(&db, &ada, playlist_id, adelie).await;
        add(&db, &remy, playlist_id, paper_comet).await;

        let page = playlists::list_items(&db, remy.id, playlist_id, None, Locale::EnUs)
            .await
            .unwrap();

        assert_eq!(page.next_after, None);
        assert_eq!(page.items.len(), 2);
        assert_eq!(page.items[0].content.id, paper_comet);
        assert_eq!(
            page.items[0].content.external_content_id,
            ExternalContentId::parse(ContentType::Movie, "9000003").unwrap()
        );
        assert_eq!(page.items[0].added_by, Some(summary(&remy)));
        assert_eq!(page.items[1].content.title, "Adélie");
        assert_eq!(page.items[1].added_by, Some(summary(&ada)));
    }

    #[database_test]
    async fn adding_a_content_twice_keeps_one_added_by_the_first(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let playlist_id = create_playlist(&db, &ada, "Weekend").await;
        share(&db, &ada, playlist_id, &[(&remy, PlaylistAccess::Edit)]).await;
        let adelie = create_movie(&db, "9000001", "Adélie").await;
        add(&db, &ada, playlist_id, adelie).await;

        add(&db, &remy, playlist_id, adelie).await;

        let page = playlists::list_items(&db, ada.id, playlist_id, None, Locale::EnUs)
            .await
            .unwrap();
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].added_by, Some(summary(&ada)));
    }

    #[database_test]
    async fn a_page_holds_40_and_the_next_starts_after_its_last_even_once_removed(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let playlist_id = create_playlist(&db, &ada, "Everything").await;
        let mut content_ids = Vec::new();
        for number in 1..=41 {
            let content_id =
                create_movie(&db, &number.to_string(), &format!("Movie {number}")).await;
            add(&db, &ada, playlist_id, content_id).await;
            content_ids.push(content_id);
        }

        let first = playlists::list_items(&db, ada.id, playlist_id, None, Locale::EnUs)
            .await
            .unwrap();
        assert_eq!(first.items.len(), 40);
        assert_eq!(first.items[0].content.title, "Movie 41");
        let next_after = first.next_after.unwrap();
        assert_eq!(next_after, first.items[39].id);
        // The page ends on Movie 2, which goes
        playlists::remove_content(&db, ada.id, playlist_id, content_ids[1])
            .await
            .unwrap();

        let next = playlists::list_items(&db, ada.id, playlist_id, Some(next_after), Locale::EnUs)
            .await
            .unwrap();

        assert_eq!(next.next_after, None);
        let next_titles: Vec<&str> = next
            .items
            .iter()
            .map(|item| item.content.title.as_str())
            .collect();
        assert_eq!(next_titles, vec!["Movie 1"]);
    }

    #[database_test]
    async fn an_unknown_content_isnt_added(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let playlist_id = create_playlist(&db, &ada, "Weekend").await;
        let adelie = create_movie(&db, "9000001", "Adélie").await;
        sqlx::query!("DELETE FROM contents WHERE id = $1", adelie as ContentId)
            .execute(&db)
            .await
            .unwrap();

        let added = playlists::add_content(&db, ada.id, playlist_id, adelie).await;

        assert!(matches!(added, Err(AddToPlaylistError::ContentNotFound)));
    }
}

mod held_contents {
    use super::*;

    #[database_test]
    async fn tells_which_search_results_the_playlist_holds_by_type_and_external_id(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let playlist_id = create_playlist(&db, &ada, "Weekend").await;
        let movie = create_movie(&db, "9000003", "The Paper Comet").await;
        support::create_content(&db, ContentType::TvShow, "9000003", "A show", None).await;
        create_movie(&db, "9000001", "Adélie").await;
        add(&db, &ada, playlist_id, movie).await;
        let movie_id = ExternalContentId::parse(ContentType::Movie, "9000003").unwrap();
        let search = [
            movie_id.clone(),
            ExternalContentId::parse(ContentType::TvShow, "9000003").unwrap(),
            ExternalContentId::parse(ContentType::Movie, "9000001").unwrap(),
            ExternalContentId::parse(ContentType::Movie, "9000002").unwrap(),
        ];

        let held = playlists::held_contents(&db, ada.id, playlist_id, &search)
            .await
            .unwrap();

        assert_eq!(held.len(), 1);
        assert_eq!(held[0].external_content_id, movie_id);
        assert_eq!(held[0].content_id, movie);
    }
}

mod holding {
    use super::*;

    #[database_test]
    async fn lists_the_users_playlists_that_hold_the_content_shared_ones_included(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let mine = create_playlist(&db, &ada, "Mine").await;
        let without = create_playlist(&db, &ada, "Without it").await;
        let shared = create_playlist(&db, &remy, "Shared").await;
        let private = create_playlist(&db, &remy, "Private").await;
        share(&db, &remy, shared, &[(&ada, PlaylistAccess::View)]).await;
        let adelie = create_movie(&db, "9000001", "Adélie").await;
        add(&db, &ada, mine, adelie).await;
        add(&db, &remy, shared, adelie).await;
        add(&db, &remy, private, adelie).await;

        let mut holding = playlists::holding(&db, ada.id, adelie).await.unwrap();

        holding.sort_by_key(ToString::to_string);
        let mut expected = vec![mine, shared];
        expected.sort_by_key(ToString::to_string);
        assert_eq!(holding, expected);
        assert!(!holding.contains(&without));
    }
}

mod share {
    use super::*;

    #[database_test]
    async fn makes_it_shared_unseen_until_the_user_leaves_their_playlists(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let bob = support::create_user(&db, "bob").await;
        let playlist_id = create_playlist(&db, &ada, "Weekend").await;

        share(
            &db,
            &ada,
            playlist_id,
            &[(&remy, PlaylistAccess::View), (&bob, PlaylistAccess::Edit)],
        )
        .await;

        assert_eq!(unseen_count(&db, &remy).await, 1);
        assert_eq!(unseen_count(&db, &bob).await, 1);
        assert!(find(&db, &remy, playlist_id).await.is_shared_unseen);
        playlists::mark_shared_seen(&db, remy.id).await.unwrap();
        assert_eq!(unseen_count(&db, &remy).await, 0);
        assert!(!find(&db, &remy, playlist_id).await.is_shared_unseen);
        assert_eq!(unseen_count(&db, &bob).await, 1);
    }

    #[database_test]
    async fn changing_access_keeps_it_seen_but_sharing_again_makes_it_unseen(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let playlist_id = create_playlist(&db, &ada, "Weekend").await;
        share(&db, &ada, playlist_id, &[(&remy, PlaylistAccess::View)]).await;
        playlists::mark_shared_seen(&db, remy.id).await.unwrap();

        share(&db, &ada, playlist_id, &[(&remy, PlaylistAccess::Edit)]).await;
        assert_eq!(unseen_count(&db, &remy).await, 0);
        assert_eq!(
            find(&db, &remy, playlist_id).await.shared_with[0].access,
            PlaylistAccess::Edit
        );

        share(&db, &ada, playlist_id, &[]).await;
        assert_eq!(my_playlists(&db, &remy).await.shared, vec![]);
        share(&db, &ada, playlist_id, &[(&remy, PlaylistAccess::View)]).await;
        assert_eq!(unseen_count(&db, &remy).await, 1);
    }

    #[database_test]
    async fn leaves_out_the_owner(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let playlist_id = create_playlist(&db, &ada, "Weekend").await;

        share(
            &db,
            &ada,
            playlist_id,
            &[(&ada, PlaylistAccess::View), (&remy, PlaylistAccess::View)],
        )
        .await;

        let playlist = find(&db, &ada, playlist_id).await;
        assert_eq!(playlist.shared_with.len(), 1);
        assert_eq!(playlist.shared_with[0].user, summary(&remy));
        assert_eq!(my_playlists(&db, &ada).await.owned.len(), 1);
    }

    #[database_test]
    async fn an_unknown_user_changes_nothing(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let gone = support::create_user(&db, "gone").await;
        let playlist_id = create_playlist(&db, &ada, "Weekend").await;
        share(&db, &ada, playlist_id, &[(&remy, PlaylistAccess::View)]).await;
        users::delete(&support::app_context(&db).await, gone.id)
            .await
            .unwrap();

        let shared =
            playlists::share(&db, ada.id, playlist_id, [(gone.id, PlaylistAccess::Edit)]).await;

        assert!(matches!(shared, Err(SharePlaylistError::UnknownUser)));
        assert_eq!(find(&db, &remy, playlist_id).await.id, playlist_id);
    }

    #[database_test]
    async fn lists_every_other_user_those_with_access_first(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let bob = support::create_user(&db, "bob").await;
        let remy = support::create_user(&db, "remy").await;
        let playlist_id = create_playlist(&db, &ada, "Weekend").await;
        share(&db, &ada, playlist_id, &[(&remy, PlaylistAccess::Edit)]).await;

        let accesses = playlists::list_access(&db, ada.id, playlist_id)
            .await
            .unwrap();

        let listed: Vec<(UserId, Option<PlaylistAccess>)> = accesses
            .into_iter()
            .map(|access| (access.user.id, access.access))
            .collect();
        assert_eq!(
            listed,
            vec![(remy.id, Some(PlaylistAccess::Edit)), (bob.id, None)]
        );
    }
}

mod allowed {
    use super::*;

    /// Has Ada create a Playlist holding Adélie, shared with Remy (View) and Bob (Edit), and returns
    /// them with the Playlist and Adélie.
    async fn shared_playlist(
        db: &Pool,
    ) -> (CurrentUser, CurrentUser, CurrentUser, PlaylistId, ContentId) {
        let ada = support::create_user(db, "ada").await;
        let remy = support::create_user(db, "remy").await;
        let bob = support::create_user(db, "bob").await;
        let playlist_id = create_playlist(db, &ada, "Weekend").await;
        share(
            db,
            &ada,
            playlist_id,
            &[(&remy, PlaylistAccess::View), (&bob, PlaylistAccess::Edit)],
        )
        .await;
        let adelie = create_movie(db, "9000001", "Adélie").await;
        add(db, &ada, playlist_id, adelie).await;
        (ada, remy, bob, playlist_id, adelie)
    }

    #[database_test]
    async fn view_access_sees_it_but_cant_add_or_remove(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let (_, remy, _, playlist_id, adelie) = shared_playlist(&db).await;
        let paper_comet = create_movie(&db, "9000003", "The Paper Comet").await;

        let added = playlists::add_content(&db, remy.id, playlist_id, paper_comet).await;
        let removed = playlists::remove_content(&db, remy.id, playlist_id, adelie).await;

        assert!(matches!(added, Err(AddToPlaylistError::NotAllowed)));
        assert!(matches!(removed, Err(PlaylistAccessError::NotAllowed)));
        assert_eq!(titles(&db, &remy, playlist_id).await, vec!["Adélie"]);
    }

    #[database_test]
    async fn edit_access_removes_what_others_added_but_cant_rename_share_or_delete(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let (ada, remy, bob, playlist_id, adelie) = shared_playlist(&db).await;

        playlists::remove_content(&db, bob.id, playlist_id, adelie)
            .await
            .unwrap();
        let renamed = playlists::rename(
            &db,
            bob.id,
            playlist_id,
            PlaylistName::parse("Bob's").unwrap(),
        )
        .await;
        let shared =
            playlists::share(&db, bob.id, playlist_id, [(remy.id, PlaylistAccess::Edit)]).await;
        let deleted = playlists::delete(&db, bob.id, playlist_id).await;

        assert_eq!(titles(&db, &ada, playlist_id).await, Vec::<String>::new());
        assert!(matches!(renamed, Err(PlaylistAccessError::NotAllowed)));
        assert!(matches!(shared, Err(SharePlaylistError::NotAllowed)));
        assert!(matches!(deleted, Err(PlaylistAccessError::NotAllowed)));
    }

    #[database_test]
    async fn a_user_its_not_shared_with_finds_nothing(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let (_, _, _, playlist_id, _) = shared_playlist(&db).await;
        let eve = support::create_user(&db, "eve").await;

        let listed = playlists::list_items(&db, eve.id, playlist_id, None, Locale::EnUs).await;
        let accesses = playlists::list_access(&db, eve.id, playlist_id).await;

        assert!(matches!(listed, Err(PlaylistAccessError::NotFound)));
        assert!(matches!(accesses, Err(PlaylistAccessError::NotFound)));
    }

    #[database_test]
    async fn the_owner_renames_and_deletes_it_for_everyone(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let (ada, remy, _, playlist_id, _) = shared_playlist(&db).await;

        playlists::rename(
            &db,
            ada.id,
            playlist_id,
            PlaylistName::parse(" Sunday ").unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(
            find(&db, &remy, playlist_id).await.name.as_deref(),
            Some("Sunday")
        );

        playlists::delete(&db, ada.id, playlist_id).await.unwrap();
        assert_eq!(my_playlists(&db, &remy).await.shared, vec![]);
    }
}

mod deleted_users {
    use super::*;

    #[database_test]
    async fn deleting_the_owner_deletes_their_playlists_for_everyone(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let playlist_id = create_playlist(&db, &ada, "Weekend").await;
        share(&db, &ada, playlist_id, &[(&remy, PlaylistAccess::View)]).await;

        users::delete(&support::app_context(&db).await, ada.id)
            .await
            .unwrap();

        assert_eq!(my_playlists(&db, &remy).await.shared, vec![]);
        assert_eq!(unseen_count(&db, &remy).await, 0);
    }

    #[database_test]
    async fn deleting_a_user_keeps_what_they_added_as_added_by_a_deleted_user(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let playlist_id = create_playlist(&db, &ada, "Weekend").await;
        share(&db, &ada, playlist_id, &[(&remy, PlaylistAccess::Edit)]).await;
        let adelie = create_movie(&db, "9000001", "Adélie").await;
        add(&db, &remy, playlist_id, adelie).await;

        users::delete(&support::app_context(&db).await, remy.id)
            .await
            .unwrap();

        let page = playlists::list_items(&db, ada.id, playlist_id, None, Locale::EnUs)
            .await
            .unwrap();
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].added_by, None);
        assert_eq!(find(&db, &ada, playlist_id).await.shared_with, vec![]);
    }
}
