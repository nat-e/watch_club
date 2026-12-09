# Port Conversations

> This full plan shows the tone and level of detail in `plan.md`. It isn't a template: use only the sections the change needs. This design was never built. Check it before reusing it for Conversations.

## 1. Introduction and goals

Users recommend Content to each other and talk about it. The Inbox shows what's new. The draft `docs/conversations/inbox.md` explains this to Users and contributors.

Quality goals, in order:

1. **One model**: recommendations and replies are Messages, with one write path and one thread to draw.
2. **Cheap reads**: the Inbox takes one query, regardless of the number of Conversations.

## 3. Context and scope

Add a `conversations` domain to the server, with its own tables and six endpoints, and a `conversations` folder in `packages/core`.

**Out of scope**: live updates. The apps refetch when a screen opens, after the User's own changes, and on focus. Leave out Phoenix's PubSub topics, which only served live updates, and stored counters.

## 4. Solution strategy

- **A recommendation is the first Message** of its Conversation, identified by its kind.
- **Each Participant keeps one read marker** for the last Message they read. Messages use UUIDv7, so Messages from others after the marker are unread.
- **Counts come from the tables** when the Inbox reads them, until that becomes slow.

## 5. Building block view

| Module | Change |
| --- | --- |
| `conversations` | new: Conversations, Participants and their markers |
| `conversations::messages` | new: what Participants post |
| `contents` | `ContentSummary`, which gives lists a title and poster |
| `routes::conversations` | the six endpoints |
| `packages/core/src/conversations` | the queries and mutations both apps use |

Every endpoint needs a signed-in User.

| Endpoint | Does | Request → response | Errors |
| --- | --- | --- | --- |
| `POST /api/conversations` | Recommends Content | `content_id`, `recipient_ids`, `text?` → `ConversationId` | 404 no Content · 422 no recipient, unknown User, text too long |
| `GET /api/conversations` | Lists the Inbox | → `InboxEntry[]` | |
| `GET /api/conversations/unread-count` | Counts the Conversations with unread Messages | → `number` | |
| `GET /api/conversations/{id}` | Opens a Conversation | → `Conversation` | 404 not found or not a Participant |
| `POST /api/conversations/{id}/messages` | Posts a Message | `text` → `Message` | 404 not found or not a Participant · 422 empty or too long |
| `PUT /api/conversations/{id}/read` | Marks it read up to a Message | `message_id` → nothing | 404 not found or not a Participant |

```rust
//! Conversations: Users recommend Content to each other, and talk about it.

/// The reason a recommendation failed.
pub enum RecommendContentError { ContentNotFound, NoRecipients, UnknownRecipient, Internal(anyhow::Error) }

/// The reason a User can't read or change a Conversation.
pub enum ConversationAccessError { ConversationNotFound, UserNotAParticipant, Internal(anyhow::Error) }

/// Starts a Conversation about the Content with the recipients, whose first Message is the recommendation, which its sender has read.
pub async fn recommend_content(sender_id: UserId, content_id: ContentId, recipient_ids: BTreeSet<UserId>, text: Option<MessageText>) -> Result<ConversationId, RecommendContentError>;

/// Lists the User's Conversations, the one with the latest Message first.
pub async fn list_inbox_entries(user_id: UserId, locale: Locale) -> Vec<InboxEntry>;

/// Counts the User's Conversations with Messages they haven't read.
pub async fn count_conversations_with_unread_messages(user_id: UserId) -> u32;

/// Returns the Conversation, with all its Messages, if the User is one of its Participants.
pub async fn get_conversation(user_id: UserId, conversation_id: ConversationId, locale: Locale) -> Result<Conversation, ConversationAccessError>;

/// Moves the User's read marker to the Message, unless it's already past it.
pub async fn mark_read_up_to(user_id: UserId, conversation_id: ConversationId, message_id: MessageId) -> Result<(), ConversationAccessError>;
```

```ts
/** Returns the query of the User's Inbox, the latest Message first. */
export function inboxEntriesQuery(): QueryOptions<InboxEntry[]>;

/** Recommends a Content, then invalidates the Inbox. */
export function useRecommendContent(): UseMutationResult<string, ApiError, Recommendation>;

/** Marks the Conversation read up to its last Message when it opens, then invalidates the unread count. */
export function useMarkConversationRead(conversation: Conversation | undefined): void;
```

## 6. Runtime view

A recommendation, then a reply:

```mermaid
sequenceDiagram
  actor Sender
  actor Recipient
  participant App as Web or mobile app
  participant Server
  participant DB as Database

  Sender->>App: recommends a Content
  App->>Server: POST /api/conversations
  Server->>DB: saves the Conversation, the recommendation and the Participants, at once
  Recipient->>App: opens the Conversation
  App->>Server: GET /api/conversations/{id}
  App->>Server: PUT /api/conversations/{id}/read
  Server->>DB: moves the marker forward
  Recipient->>App: replies
  App->>Server: POST /api/conversations/{id}/messages
  Server->>DB: saves the Message, and moves its author's marker to it
```

`recommend_content` doesn't first read the Content or recipients. Foreign keys reject unknown IDs, and the constraint name identifies which one failed. This saves two queries and handles a User deleted in the meantime.

```text
conversations::recommend_content(sender, content_id, recipients, text)
├─ checks there's a recipient besides the sender      → NoRecipients
└─ transaction
   ├─ inserts the Conversation                        → ContentNotFound
   ├─ messages::insert_recommendation(conversation, sender, text)
   └─ inserts the Participants                        → UnknownRecipient
```

The marker only moves forward. Two tabs can't move it back, and the app can send it on every open.

## 8. Crosscutting concepts

**Data model**: every User reference is nullable. Deleting a User keeps their Messages and their place, shown as a deleted User.

```mermaid
erDiagram
  contents ||--o{ conversations : "is about"
  conversations ||--|{ participants : "has"
  users |o--o{ participants : "is"
  conversations ||--|{ messages : "holds"
  users |o--o{ messages : "writes"

  users {
    uuid id PK
  }
  contents {
    uuid id PK
  }
  conversations {
    uuid id PK
    uuid content_id FK
  }
  participants {
    uuid conversation_id FK "unique with user_id"
    uuid user_id FK "null once deleted"
    uuid last_read_message_id FK "null before reading"
  }
  messages {
    uuid id PK "UUIDv7, in posting order"
    uuid conversation_id FK
    uuid author_id FK "null once deleted"
    message_kind kind "recommendation or text"
    text body "none for a bare recommendation"
  }

  classDef new fill:#dcfce7,stroke:#16a34a,color:#14532d
  classDef existing fill:#f1f5f9,stroke:#94a3b8,color:#475569
  class conversations,participants,messages new
  class users,contents existing
```

A check allows only the recommendation to have no text. The index on `messages (conversation_id, id)` supports finding the last Message and counting unread Messages.

**Access**: each query that reads, posts, or marks read checks that the User is a Participant. The route returns the same 404 for `ConversationNotFound` and `UserNotAParticipant`, so an ID reveals nothing about who talks about what.

**Observability**:

- **Traces**: `recommend_content`, `post_message`, and `mark_read_up_to`, with `conversation.id`. Never trace Messages' text.
- **Metrics**: nothing new. HTTP and database metrics show endpoint use and Inbox query time.
- **Logs and errors**: nothing new. Both error enums map to 404s and 422s, which don't reach Sentry.

## 9. Architecture decisions

| Decision | Dropped | Why |
| --- | --- | --- |
| The recommendation is a Message | a table of recommendations | two write paths, and an Inbox that merges two kinds of rows |
| One read marker per Participant | a read flag per Message | a row per Message and Participant, for what one marker answers |
| Counts on read | stored counters | a write on every Participant per Message, and counts that drift |
| Nullable references to deleted Users | anonymous rows in `users` | queries listing Users would have to omit them, and the Username would stay taken |

## 10. Quality requirements

| Scenario | Result |
| --- | --- |
| A User recommends to themselves only | 422 `NoRecipients` |
| Two tabs mark read up to different Messages | the marker stays on the later one |
| A Participant is deleted | the others keep the Conversation, with a deleted User's Messages |
| A User who isn't a Participant opens it | 404, as for an unknown ID |

## 12. Glossary

- A **Conversation** can be about any **Content**, **Sports Events** included, never a **TV Show Episode**.
- Drop "Every **Participant** sees how far the other **Participants** have read", which the ticket leaves out.

Draft: `docs/conversations/inbox.md`, new. Add `docs/domains/conversations.md` and the domain's LikeC4 data model with the code.
