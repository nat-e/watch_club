//! Conversations, through `domain::conversations`: recommending a Content, the Inbox, reading a
//! Conversation, posting in it, moving the read marker, and who recommended a Content.

use sqlx::PgPool;
use watch_club::{
    db::Pool,
    domain::{
        accounts::{
            preferences::Locale,
            users::{self, CurrentUser, UserSummary},
        },
        contents::{ContentId, ContentType},
        conversations::{
            self, Conversation, ConversationAccessError, ConversationId, ConversationSummary,
            MessageId, MessageText, RecommendContentError,
        },
    },
};
use watch_club_test_macros::database_test;

use crate::support;

/// Saves Adélie, a Movie, and returns its ID.
async fn create_adelie(db: &Pool) -> ContentId {
    support::create_content(
        db,
        ContentType::Movie,
        "9000001",
        "Adélie",
        Some("2003-10-08"),
    )
    .await
}

async fn post(
    db: &Pool,
    author: &CurrentUser,
    conversation_id: ConversationId,
    text: &str,
) -> MessageId {
    conversations::post_message(
        &support::app_context(db).await,
        author.id,
        conversation_id,
        MessageText::parse(text).unwrap(),
    )
    .await
    .unwrap()
    .id
}

async fn inbox(db: &Pool, user: &CurrentUser) -> Vec<ConversationSummary> {
    conversations::list_for_user(db, user.id, Locale::EnUs)
        .await
        .unwrap()
}

async fn unread_count(db: &Pool, user: &CurrentUser) -> i64 {
    conversations::count_unread(db, user.id).await.unwrap()
}

async fn open(db: &Pool, user: &CurrentUser, conversation_id: ConversationId) -> Conversation {
    conversations::get(db, user.id, conversation_id, Locale::EnUs)
        .await
        .unwrap()
}

async fn mark_read(
    db: &Pool,
    user: &CurrentUser,
    conversation_id: ConversationId,
    message_id: MessageId,
) {
    conversations::mark_read(
        &support::app_context(db).await,
        user.id,
        conversation_id,
        message_id,
    )
    .await
    .unwrap();
}

fn summary(user: &CurrentUser) -> UserSummary {
    UserSummary {
        id: user.id,
        username: user.username.clone(),
        profile_picture_id: user.profile_picture_id,
    }
}

/// Returns the number of saved Conversations, which a failed recommendation leaves unchanged.
async fn conversation_count(db: &Pool) -> i64 {
    sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM conversations"#)
        .fetch_one(db)
        .await
        .unwrap()
}

mod recommend_content {
    use super::*;

    #[database_test]
    async fn starts_a_conversation_whose_first_message_is_the_recommendation(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let content_id = create_adelie(&db).await;

        let conversation_id =
            support::recommend_content(&db, &ada, content_id, &[&remy], Some(" You'll love it "))
                .await;

        let conversation = open(&db, &remy, conversation_id).await;
        assert_eq!(conversation.content.id, content_id);
        assert_eq!(conversation.content.title, "Adélie");
        assert_eq!(
            conversation.participants,
            vec![summary(&ada), summary(&remy)]
        );
        assert_eq!(conversation.messages.len(), 1);
        assert_eq!(conversation.messages[0].author, Some(summary(&ada)));
        assert_eq!(
            conversation.messages[0].text.as_deref(),
            Some("You'll love it")
        );
        assert_eq!(conversation.read_up_to, None);
    }

    #[database_test]
    async fn takes_a_recommendation_without_text(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let content_id = create_adelie(&db).await;

        let conversation_id =
            support::recommend_content(&db, &ada, content_id, &[&remy], None).await;

        let conversation = open(&db, &remy, conversation_id).await;
        assert_eq!(conversation.messages[0].text, None);
    }

    #[database_test]
    async fn counts_the_sender_and_a_repeated_recipient_once(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let content_id = create_adelie(&db).await;

        let conversation_id =
            support::recommend_content(&db, &ada, content_id, &[&remy, &ada, &remy], None).await;

        let conversation = open(&db, &ada, conversation_id).await;
        assert_eq!(
            conversation.participants,
            vec![summary(&ada), summary(&remy)]
        );
    }

    #[database_test]
    async fn starts_another_conversation_each_time(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let content_id = create_adelie(&db).await;

        support::recommend_content(&db, &ada, content_id, &[&remy], None).await;
        support::recommend_content(&db, &ada, content_id, &[&remy], None).await;

        assert_eq!(inbox(&db, &remy).await.len(), 2);
    }

    #[database_test]
    async fn refuses_a_recommendation_to_the_sender_only_or_to_nobody(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let content_id = create_adelie(&db).await;

        let to_herself = conversations::recommend_content(
            &support::app_context(&db).await,
            ada.id,
            content_id,
            &[ada.id],
            None,
        )
        .await;
        let to_nobody = conversations::recommend_content(
            &support::app_context(&db).await,
            ada.id,
            content_id,
            &[],
            None,
        )
        .await;

        assert!(matches!(
            to_herself,
            Err(RecommendContentError::NoRecipients)
        ));
        assert!(matches!(
            to_nobody,
            Err(RecommendContentError::NoRecipients)
        ));
        assert_eq!(conversation_count(&db).await, 0);
    }

    #[database_test]
    async fn refuses_an_unknown_recipient_and_saves_nothing(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let content_id = create_adelie(&db).await;
        users::delete(&support::app_context(&db).await, remy.id)
            .await
            .unwrap();

        let result = conversations::recommend_content(
            &support::app_context(&db).await,
            ada.id,
            content_id,
            &[remy.id],
            None,
        )
        .await;

        assert!(matches!(
            result,
            Err(RecommendContentError::UnknownRecipient)
        ));
        assert_eq!(conversation_count(&db).await, 0);
    }

    #[database_test]
    async fn refuses_an_unknown_content(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let content_id = create_adelie(&db).await;
        sqlx::query!("DELETE FROM contents")
            .execute(&db)
            .await
            .unwrap();

        let result = conversations::recommend_content(
            &support::app_context(&db).await,
            ada.id,
            content_id,
            &[remy.id],
            None,
        )
        .await;

        assert!(matches!(
            result,
            Err(RecommendContentError::ContentNotFound)
        ));
    }
}

mod list_recipients {
    use super::*;

    #[database_test]
    async fn lists_every_other_user_by_username(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let remy = support::create_user(&db, "remy").await;
        let ada = support::create_user(&db, "ada").await;
        let zoe = support::create_user(&db, "zoe").await;

        let recipients = conversations::list_recipients(&db, remy.id).await.unwrap();

        assert_eq!(recipients, vec![summary(&ada), summary(&zoe)]);
    }
}

mod inbox {
    use super::*;

    #[database_test]
    async fn shows_a_new_recommendation_as_unread_to_its_recipients_only(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let content_id = create_adelie(&db).await;

        let conversation_id =
            support::recommend_content(&db, &ada, content_id, &[&remy], Some("Watch it")).await;

        let remy_inbox = inbox(&db, &remy).await;
        assert_eq!(remy_inbox.len(), 1);
        assert_eq!(remy_inbox[0].id, conversation_id);
        assert_eq!(remy_inbox[0].unread_message_count, 1);
        assert_eq!(remy_inbox[0].recommendation, remy_inbox[0].last_message);
        assert_eq!(unread_count(&db, &remy).await, 1);
        assert_eq!(inbox(&db, &ada).await[0].unread_message_count, 0);
        assert_eq!(unread_count(&db, &ada).await, 0);
    }

    #[database_test]
    async fn lists_the_conversation_with_the_latest_message_first(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let content_id = create_adelie(&db).await;
        let first = support::recommend_content(&db, &ada, content_id, &[&remy], None).await;
        let second = support::recommend_content(&db, &ada, content_id, &[&remy], None).await;

        post(&db, &remy, first, "Loved it").await;

        let ids: Vec<_> = inbox(&db, &ada)
            .await
            .iter()
            .map(|entry| entry.id)
            .collect();
        assert_eq!(ids, vec![first, second]);
        let entry = &inbox(&db, &ada).await[0];
        assert_eq!(entry.last_message.text.as_deref(), Some("Loved it"));
        assert_eq!(entry.last_message.author, Some(summary(&remy)));
        assert_eq!(entry.unread_message_count, 1);
    }

    #[database_test]
    async fn counts_conversations_rather_than_messages(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let content_id = create_adelie(&db).await;
        let conversation_id =
            support::recommend_content(&db, &ada, content_id, &[&remy], None).await;

        post(&db, &ada, conversation_id, "Seriously").await;

        assert_eq!(inbox(&db, &remy).await[0].unread_message_count, 2);
        assert_eq!(unread_count(&db, &remy).await, 1);
    }
}

mod get {
    use super::*;

    #[database_test]
    async fn lists_the_messages_in_posting_order(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let content_id = create_adelie(&db).await;
        let conversation_id =
            support::recommend_content(&db, &ada, content_id, &[&remy], None).await;

        post(&db, &remy, conversation_id, "One").await;
        post(&db, &ada, conversation_id, "Two").await;
        post(&db, &remy, conversation_id, "Three").await;

        let texts: Vec<_> = open(&db, &ada, conversation_id)
            .await
            .messages
            .into_iter()
            .map(|message| message.text)
            .collect();
        assert_eq!(
            texts,
            vec![
                None,
                Some("One".to_owned()),
                Some("Two".to_owned()),
                Some("Three".to_owned())
            ]
        );
    }

    #[database_test]
    async fn hides_a_conversation_from_non_participants(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let zoe = support::create_user(&db, "zoe").await;
        let content_id = create_adelie(&db).await;
        let conversation_id =
            support::recommend_content(&db, &ada, content_id, &[&remy], None).await;
        let recommendation_id = open(&db, &ada, conversation_id).await.messages[0].id;

        let opened = conversations::get(&db, zoe.id, conversation_id, Locale::EnUs).await;
        let posted = conversations::post_message(
            &support::app_context(&db).await,
            zoe.id,
            conversation_id,
            MessageText::parse("Hi").unwrap(),
        )
        .await;
        let marked = conversations::mark_read(
            &support::app_context(&db).await,
            zoe.id,
            conversation_id,
            recommendation_id,
        )
        .await;

        assert!(matches!(opened, Err(ConversationAccessError::NotFound)));
        assert!(matches!(posted, Err(ConversationAccessError::NotFound)));
        assert!(matches!(marked, Err(ConversationAccessError::NotFound)));
        assert_eq!(open(&db, &ada, conversation_id).await.messages.len(), 1);
    }
}

mod read_marker {
    use super::*;

    #[database_test]
    async fn starts_on_the_recommendation_for_the_sender(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let content_id = create_adelie(&db).await;

        let conversation_id =
            support::recommend_content(&db, &ada, content_id, &[&remy], None).await;

        let conversation = open(&db, &ada, conversation_id).await;
        assert_eq!(conversation.read_up_to, Some(conversation.messages[0].id));
    }

    #[database_test]
    async fn moves_to_the_message_read(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let content_id = create_adelie(&db).await;
        let conversation_id =
            support::recommend_content(&db, &ada, content_id, &[&remy], None).await;
        let recommendation_id = open(&db, &remy, conversation_id).await.messages[0].id;

        mark_read(&db, &remy, conversation_id, recommendation_id).await;

        assert_eq!(
            open(&db, &remy, conversation_id).await.read_up_to,
            Some(recommendation_id)
        );
        assert_eq!(unread_count(&db, &remy).await, 0);
    }

    #[database_test]
    async fn only_moves_forward(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let content_id = create_adelie(&db).await;
        let conversation_id =
            support::recommend_content(&db, &ada, content_id, &[&remy], None).await;
        let recommendation_id = open(&db, &remy, conversation_id).await.messages[0].id;
        let reply_id = post(&db, &ada, conversation_id, "Seriously").await;

        mark_read(&db, &remy, conversation_id, reply_id).await;
        mark_read(&db, &remy, conversation_id, recommendation_id).await;

        assert_eq!(
            open(&db, &remy, conversation_id).await.read_up_to,
            Some(reply_id)
        );
    }

    #[database_test]
    async fn ignores_a_message_of_another_conversation(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let content_id = create_adelie(&db).await;
        let first = support::recommend_content(&db, &ada, content_id, &[&remy], None).await;
        let second = support::recommend_content(&db, &ada, content_id, &[&remy], None).await;
        let other_message_id = open(&db, &remy, second).await.messages[0].id;

        mark_read(&db, &remy, first, other_message_id).await;

        assert_eq!(open(&db, &remy, first).await.read_up_to, None);
    }

    #[database_test]
    async fn moves_to_the_message_its_participant_posts(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let content_id = create_adelie(&db).await;
        let conversation_id =
            support::recommend_content(&db, &ada, content_id, &[&remy], None).await;

        let reply_id = post(&db, &remy, conversation_id, "On it").await;

        assert_eq!(
            open(&db, &remy, conversation_id).await.read_up_to,
            Some(reply_id)
        );
        assert_eq!(unread_count(&db, &remy).await, 0);
        assert_eq!(unread_count(&db, &ada).await, 1);
    }
}

mod recommenders_by_content {
    use std::collections::HashMap;

    use super::*;

    /// Returns who recommended the Content to the User, the latest recommendation first.
    async fn recommenders(
        db: &Pool,
        user: &CurrentUser,
        content_id: ContentId,
    ) -> Vec<UserSummary> {
        conversations::recommenders_by_content(db, user.id, &[content_id])
            .await
            .unwrap()
            .remove(&content_id)
            .unwrap_or_default()
    }

    #[database_test]
    async fn lists_the_latest_recommendation_first_whatever_the_replies_since(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let zoe = support::create_user(&db, "zoe").await;
        let content_id = create_adelie(&db).await;
        let first = support::recommend_content(&db, &remy, content_id, &[&ada], None).await;
        support::recommend_content(&db, &zoe, content_id, &[&ada], None).await;

        post(&db, &remy, first, "Seen it yet?").await;

        assert_eq!(
            recommenders(&db, &ada, content_id).await,
            vec![summary(&zoe), summary(&remy)]
        );
    }

    #[database_test]
    async fn lists_a_user_who_recommended_it_twice_once_at_their_latest(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let zoe = support::create_user(&db, "zoe").await;
        let content_id = create_adelie(&db).await;

        support::recommend_content(&db, &remy, content_id, &[&ada], None).await;
        support::recommend_content(&db, &zoe, content_id, &[&ada], None).await;
        support::recommend_content(&db, &remy, content_id, &[&ada], None).await;

        assert_eq!(
            recommenders(&db, &ada, content_id).await,
            vec![summary(&remy), summary(&zoe)]
        );
    }

    #[database_test]
    async fn leaves_out_the_users_own_recommendations(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let content_id = create_adelie(&db).await;
        let conversation_id =
            support::recommend_content(&db, &ada, content_id, &[&remy], None).await;

        // A reply isn't a recommendation
        post(&db, &remy, conversation_id, "Loved it").await;

        assert_eq!(recommenders(&db, &ada, content_id).await, vec![]);
    }

    #[database_test]
    async fn leaves_out_recommendations_between_other_users(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let zoe = support::create_user(&db, "zoe").await;
        let content_id = create_adelie(&db).await;

        support::recommend_content(&db, &remy, content_id, &[&zoe], None).await;

        assert_eq!(recommenders(&db, &ada, content_id).await, vec![]);
    }

    #[database_test]
    async fn leaves_out_deleted_users(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let zoe = support::create_user(&db, "zoe").await;
        let content_id = create_adelie(&db).await;
        support::recommend_content(&db, &remy, content_id, &[&ada], None).await;
        support::recommend_content(&db, &zoe, content_id, &[&ada], None).await;

        users::delete(&support::app_context(&db).await, zoe.id)
            .await
            .unwrap();

        assert_eq!(
            recommenders(&db, &ada, content_id).await,
            vec![summary(&remy)]
        );
    }

    #[database_test]
    async fn tells_the_contents_apart(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let zoe = support::create_user(&db, "zoe").await;
        let adelie = create_adelie(&db).await;
        let brambles =
            support::create_content(&db, ContentType::Movie, "9000002", "Brambles", None).await;
        let corvee =
            support::create_content(&db, ContentType::Movie, "9000003", "Corvée", None).await;
        support::recommend_content(&db, &remy, adelie, &[&ada], None).await;
        support::recommend_content(&db, &zoe, brambles, &[&ada], None).await;
        // Not asked about
        support::recommend_content(&db, &zoe, corvee, &[&ada], None).await;

        let recommenders = conversations::recommenders_by_content(&db, ada.id, &[adelie, brambles])
            .await
            .unwrap();

        assert_eq!(
            recommenders,
            HashMap::from([
                (adelie, vec![summary(&remy)]),
                (brambles, vec![summary(&zoe)]),
            ])
        );
    }
}

mod deletions {
    use super::*;

    #[database_test]
    async fn keeps_a_deleted_users_messages_without_them_among_the_participants(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let zoe = support::create_user(&db, "zoe").await;
        let content_id = create_adelie(&db).await;
        let conversation_id =
            support::recommend_content(&db, &ada, content_id, &[&remy, &zoe], Some("Watch it"))
                .await;

        users::delete(&support::app_context(&db).await, ada.id)
            .await
            .unwrap();

        let conversation = open(&db, &remy, conversation_id).await;
        assert_eq!(
            conversation.participants,
            vec![summary(&remy), summary(&zoe)]
        );
        assert_eq!(conversation.messages[0].author, None);
        assert_eq!(conversation.messages[0].text.as_deref(), Some("Watch it"));
        assert_eq!(inbox(&db, &remy).await[0].recommendation.author, None);
    }

    #[database_test]
    async fn deletes_a_contents_conversations_with_it(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let content_id = create_adelie(&db).await;
        let conversation_id =
            support::recommend_content(&db, &ada, content_id, &[&remy], None).await;
        let recommendation_id = open(&db, &remy, conversation_id).await.messages[0].id;
        mark_read(&db, &remy, conversation_id, recommendation_id).await;

        sqlx::query!("DELETE FROM contents")
            .execute(&db)
            .await
            .unwrap();

        assert_eq!(conversation_count(&db).await, 0);
        assert_eq!(inbox(&db, &remy).await, vec![]);
    }
}
