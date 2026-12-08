# Port Conversations

> An example of a plan that follows `plan.md`, for its tone and level of detail. It's not a template: each plan takes the sections its change needs. Its design was never built, so don't reuse it for Conversations without checking it.

## Summary

The ticket ports Conversations: Users recommend Content to each other and talk about it, and the Inbox shows what's new.

We add a `conversations` domain to the server, with its own tables and endpoints, and a `conversations` folder to `packages/core`. The design rests on two choices: a recommendation is stored as the first Message of its Conversation, and each Participant keeps one read marker, from which the server counts unread Messages when it reads them.

## Out of scope

- **Live updates**: no WebSocket, server-sent events or polling. The apps refetch when a screen opens, after the User's own changes, and when the app comes back to the foreground, as TanStack Query already does.
- **Phoenix's PubSub topics**, which only served live updates.
- **Stored counters or caches**: every count comes from the tables, until it's slow.

## Overview

The new domain sits beside the others in the server. Its queries read `users` and `content_localizations` directly, for the names, titles and posters they show.

```mermaid
flowchart LR
  web["Web app"] --> api
  mobile["Mobile app"] --> api
  subgraph server["Server"]
    api["API<br/>routes::conversations"]
    conversations["conversations"]
    contents["contents"]
    accounts["accounts"]
  end
  db[("Database")]

  api --> conversations
  conversations -- "ContentSummary" --> contents
  conversations -- "User" --> accounts
  conversations -- "writes its tables, reads users and content_localizations" --> db

  classDef new fill:#dcfce7,stroke:#16a34a,color:#14532d
  classDef changed fill:#fef3c7,stroke:#d97706,color:#78350f
  classDef existing fill:#f1f5f9,stroke:#94a3b8,color:#475569
  class conversations new
  class api,contents,web,mobile changed
  class accounts,db existing
```

The apps talk to the server through six endpoints. A recommendation and a reply go as follows:

```mermaid
sequenceDiagram
  actor Sender
  actor Recipient
  participant App as Web or mobile app
  participant Server
  participant DB as Database

  Sender->>App: recommends a Content
  App->>Server: POST /api/conversations
  Server->>DB: inserts the Conversation, the recommendation and the Participants, in one transaction
  Server-->>App: ConversationId

  Recipient->>App: opens the Inbox
  App->>Server: GET /api/conversations
  Server->>DB: reads the Conversations, their Contents, last Messages and unread counts
  Server-->>App: InboxEntry[]

  Recipient->>App: opens the Conversation
  App->>Server: GET /api/conversations/{id}
  Server-->>App: Conversation
  App->>Server: PUT /api/conversations/{id}/read
  Server->>DB: moves the marker forward

  Recipient->>App: replies
  App->>Server: POST /api/conversations/{id}/messages
  Server->>DB: inserts the Message, and moves its author's marker to it
```

Storing the recommendation as a Message keeps one model for everything a Conversation holds. There's a single write path for Messages, the Inbox reads one kind of row, and the apps draw one thread. A Message's `kind` tells the recommendation apart, and only it may have no text.

The read marker is the last Message a Participant has read. Messages are UUIDv7, so their IDs sort in posting order: the unread Messages are those after the marker, by others. One marker per Participant answers every question the Inbox asks, without a row per Message read.

## Design

### Data model

Three tables. A Participant is a row of its own, because a Conversation's people are set once, when it starts, and each keeps their marker. Every reference to a User is nullable: the glossary keeps a deleted User's Messages and place in their Conversations, so deleting a User sets them to null rather than deleting the rows.

```mermaid
erDiagram
  users |o--o{ conversations : "recommends"
  contents ||--o{ conversations : "is about"
  conversations ||--|{ participants : "has"
  users |o--o{ participants : "is"
  conversations ||--|{ messages : "holds"
  users |o--o{ messages : "writes"
  messages |o--o{ participants : "was read up to"

  users {
    uuid id PK
  }
  contents {
    uuid id PK
  }
  conversations {
    uuid id PK
    uuid content_id FK
    uuid recommended_by FK "null once deleted"
    timestamptz inserted_at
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
    timestamptz inserted_at
  }

  classDef new fill:#dcfce7,stroke:#16a34a,color:#14532d
  classDef existing fill:#f1f5f9,stroke:#94a3b8,color:#475569
  class conversations,participants,messages new
  class users,contents existing
```

`participants` has a unique constraint on `(conversation_id, user_id)`, which keeps each User once in a Conversation. Postgres backs it with an index, which also serves the access check below. It can't be the primary key, since `user_id` becomes null when the User is deleted. Postgres treats nulls as distinct, so a Conversation can keep several deleted Users.

A check lets only the recommendation have no text. The index on `messages (conversation_id, id)` serves the reads below.

### Starting a Conversation

`recommend_content` is the only write that touches the three tables. It inserts the Conversation, the recommendation and the Participants in one transaction, so a Conversation never exists without its first Message or its Participants. The sender's marker starts on the recommendation.

```mermaid
flowchart LR
  start(["recommend_content"])
  recipients["a recipient<br/>besides the sender"]
  subgraph transaction
    direction LR
    conversation["inserts the<br/>Conversation"]
    recommendation["messages::<br/>insert_recommendation"]
    participants["inserts the<br/>Participants"]
  end
  done(["ConversationId"])

  start --> recipients --> conversation --> recommendation --> participants --> done

  recipients -. no .-> noRecipients(["NoRecipients"])
  conversation -. "unknown Content" .-> notFound(["ContentNotFound"])
  participants -. "unknown User" .-> unknown(["UnknownRecipient"])

  classDef new fill:#dcfce7,stroke:#16a34a,color:#14532d
  classDef error fill:#fee2e2,stroke:#dc2626,color:#7f1d1d
  class recipients,conversation,recommendation,participants new
  class noRecipients,notFound,unknown error
```

Neither the Content nor the recipients are read first: the foreign keys reject an unknown one, and `recommend_content` tells which from the constraint's name. That saves two queries, and also covers a User deleted in the meantime. Any Content can be recommended, so there's nothing else to check about it.

The route turns `ContentNotFound` into a 404, and the other errors into a 422. It parses the text into a `MessageText`, 1 to 2,000 characters, when it reads the request, so the domain never sees an invalid one.

### Reading the Inbox

`list_inbox_entries` takes one query, whatever the number of Conversations. It reads the User's Conversations with, for each, its Content's title and poster in the User's Locale, its Participants, its last Message, and the number of Messages after the User's marker by others. The `(conversation_id, id)` index serves the last Message and the count.

Counting on read costs little here: a Conversation is a few friends and a few Messages a day. A stored counter would make every Message update each Participant's row, and could drift.

`count_conversations_with_unread_messages`, for the badge, is the same count, cut down to a number.

```rust
pub async fn list_inbox_entries(user_id, locale) -> Vec<InboxEntry>
pub async fn count_conversations_with_unread_messages(user_id) -> u32
```

### Moving the read marker

`mark_read_up_to` sets the marker to the Message the app last showed, only if it's after the current one. Two tabs, or a screen left open on an older Message, can then never move it back. The same request twice does nothing more, so the app can send it on every open. Posting a Message moves its author's marker to it, in the same statement, so a User's own Messages never count as unread.

### Access

Reading a Conversation, posting in it and moving its marker first check that the User is one of its Participants, in the same query as the rest. The domain says why it refused: `ConversationNotFound` or `UserNotAParticipant`. The route answers both with the same 404, so an ID tells nothing about who talks about what. Hiding the difference is the API's choice, not the domain's.

```rust
pub enum ConversationAccessError { ConversationNotFound, UserNotAParticipant, Internal(anyhow::Error) }
```

### Clients

`packages/core/src/conversations` holds the queries and mutations both apps use. Each mutation invalidates what it changes: recommending invalidates the Inbox, posting the Conversation and the Inbox, marking read the unread count. The badge refetches on focus, which TanStack Query does on the web, and the mobile app's `focusManager` already does on `AppState`.

## Alternatives

- **A table of recommendations apart from Messages**: two write paths, and an Inbox that merges two kinds of rows.
- **A read flag per Message and Participant**: a row per Message for each Participant, to answer what one marker answers.
- **Stored unread counters**: a write on every Participant for each Message, and a count that can drift from the Messages.
- **Keeping deleted Users as anonymous rows in `users`**: every reference would stay non-null, and `(conversation_id, user_id)` could be `participants`' primary key. But every query that lists Users would have to leave them out, and deleting a User would no longer free their Username.
- **Asking `contents` for titles and posters**: a new function, and a second query for the Inbox, where a join does the job.

## Observability

- **Traces**: `recommend_content`, `post_message` and `mark_read_up_to` get `#[tracing::instrument]` with `conversation.id`. With the HTTP and database spans, that's the whole trace. Never the Messages' text.
- **Metrics**: nothing new. `http.server.request.duration`, by route, shows how much each endpoint is used and how fast it answers, and `db.client.operation.duration` how long the Inbox's query takes.
- **Logs and errors**: nothing new. `RecommendContentError` and `ConversationAccessError` are answers to the User, 404 or 422, which don't reach Sentry.

## Reference

The exact contracts, to check once the design makes sense.

### API

Every endpoint needs a signed-in User.

| Endpoint | Does | Request → response | Errors |
| --- | --- | --- | --- |
| `POST /api/conversations` | Recommends Content | `content_id`, `recipient_ids`, `text?` → `ConversationId` | 404 no Content · 422 no recipient, unknown User, text too long |
| `GET /api/conversations` | Lists the Inbox | → `InboxEntry[]` | |
| `GET /api/conversations/unread-count` | Counts the Conversations with unread Messages | → `number` | |
| `GET /api/conversations/{id}` | Opens a Conversation | → `Conversation` | 404 not found or not a Participant |
| `POST /api/conversations/{id}/messages` | Posts a Message | `text` → `Message` | 404 not found or not a Participant · 422 empty or too long |
| `PUT /api/conversations/{id}/read` | Marks it read up to a Message | `message_id` → nothing | 404 not found or not a Participant |

### `conversations`

```rust
//! Conversations: Users recommend Content to each other, and talk about it.

pub struct ConversationId(Uuid);

/// A Conversation, as its Participants see it.
pub struct Conversation {
    pub id: ConversationId,
    pub content: ContentSummary,
    /// None once the User is deleted
    pub recommended_by: Option<User>,
    pub participants: Vec<Participant>,
    pub messages: Vec<Message>,
}

/// A User in a Conversation, and how far they read it.
pub struct Participant {
    /// None once the User is deleted
    pub user: Option<User>,
    pub last_read_message_id: Option<MessageId>,
}

/// A Conversation, as the Inbox lists it.
pub struct InboxEntry {
    pub id: ConversationId,
    pub content: ContentSummary,
    pub participants: Vec<Participant>,
    pub last_message: Message,
    pub unread_message_count: u32,
}

/// The reason a recommendation failed.
pub enum RecommendContentError {
    ContentNotFound,
    /// None, or only the sender
    NoRecipients,
    UnknownRecipient,
    Internal(anyhow::Error),
}

/// The reason a User can't read or change a Conversation.
pub enum ConversationAccessError {
    ConversationNotFound,
    UserNotAParticipant,
    Internal(anyhow::Error),
}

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

### `conversations::messages`

```rust
//! Messages: what Participants post in a Conversation.

pub struct MessageId(Uuid);

/// The text of a Message: 1 to 2,000 characters, without the spaces around it.
pub struct MessageText(String);

pub enum MessageKind { Recommendation, Text }

/// Something a Participant posted.
pub struct Message {
    pub id: MessageId,
    /// None once the User is deleted
    pub author: Option<User>,
    pub kind: MessageKind,
    /// None for a recommendation without text
    pub text: Option<String>,
    pub posted_at: Timestamp,
}

/// Posts a text Message, which its author has read.
pub async fn post_message(author_id: UserId, conversation_id: ConversationId, text: MessageText) -> Result<Message, ConversationAccessError>;
```

### `contents`

```rust
// New

/// A Content as lists show it: its type, title and poster, in a Locale.
pub struct ContentSummary { id, content_type, external_id, title, poster }

// Unchanged

pub async fn search(query, scope, page, locale) -> SearchResults
pub async fn get_by_external_id(external_content_id, locale) -> Option<Content>
pub async fn refresh(content_id)
pub async fn save_if_stale(external_content_id, max_age) -> Option<ContentId>
```

### `packages/core/src/conversations`

```ts
/** Returns the query of the User's Inbox, the latest Message first. */
export function inboxEntriesQuery(): QueryOptions<InboxEntry[]>;

/** Returns the query of the number of Conversations with unread Messages, which refetches when the app comes back to the foreground. */
export function conversationsWithUnreadMessagesCountQuery(): QueryOptions<number>;

/** Returns the query of a Conversation, with its Messages. */
export function conversationQuery(conversationId: string): QueryOptions<Conversation>;

/** Recommends a Content, then invalidates the Inbox. */
export function useRecommendContent(): UseMutationResult<string, ApiError, Recommendation>;

/** Posts a Message, then invalidates the Conversation and the Inbox. */
export function usePostMessage(conversationId: string): UseMutationResult<Message, ApiError, string>;

/** Marks the Conversation read up to its last Message when it opens, then invalidates the unread count. */
export function useMarkConversationRead(conversation: Conversation | undefined): void;

/** Groups the Messages by author and day, as both apps show them. */
export function groupMessagesByAuthorAndDay(messages: Message[]): MessageGroup[];
```

## Docs

- **Glossary**: a Conversation can be about any Content, Sports Events included, never a TV Show Episode. It drops "Every Participant sees how far the other Participants have read", which the ticket leaves out.
- **`docs/domains/conversations.md`**: a new page, with the domain's flows between containers.
- **LikeC4**: the Conversations component is no longer planned, and its three tables join the data model.
