# Conversations

Conversations lets Users recommend Content to each other, and talk about it in their Inbox. The recommendation is a Conversation's first Message, and each Participant has read the Conversation up to one Message, after which the Messages are unread. The `recommended_contents` view says which Contents other Users recommended to each User, for Browse's Recommended by friends filter, and Conversations also tells Browse, Home and My Requests who recommended each Content. The [glossary](../glossary.md#conversations) has its terms and rules.

## Recommend Content

A User recommends a Content from its page, to any other Users. The Content's page lists the User's Conversations about it from the Inbox, so recommending reloads only the Inbox. The mobile app works the same way.

```mermaid
sequenceDiagram
  actor User
  participant Web as Web app
  participant Server
  participant Database

  User->>Web: opens Recommend on a Content's page
  Web->>Server: GET /api/conversations/recipients
  Server->>Database: reads every other User
  User->>Web: picks Users, writes why they'll love it
  Web->>Server: POST /api/conversations
  Server->>Database: saves the Conversation, the recommendation and the Participants, at once
  Server-->>Web: the Conversation's ID
  Web->>Server: GET /api/conversations
  Server-->>Web: the Inbox, with the new Conversation on the Content's page
```

## Read and reply

The Inbox and the link to it count the unread Messages, from each Participant's read marker. Opening a Conversation moves the User's marker to its last Message, in a request of its own, as the web app loads a page's data before it opens. There are no live updates: the apps fetch again when a screen opens, when the app comes back to the foreground, and after the User's own changes. The mobile app works the same way.

```mermaid
sequenceDiagram
  actor User
  participant Web as Web app
  participant Server
  participant Database

  User->>Web: opens the Inbox
  Web->>Server: GET /api/conversations
  Server->>Database: reads the User's Conversations, with their Content, recommendation, last Message and unread count
  User->>Web: opens a Conversation
  Web->>Server: GET /api/conversations/{id}
  Server-->>Web: its Messages and the User's read marker, which places the unread line
  Web->>Server: PUT /api/conversations/{id}/read, up to the last Message shown
  Server->>Database: moves the marker forward, never back
  User->>Web: replies
  Web->>Server: POST /api/conversations/{id}/messages
  Server->>Database: saves the Message, and moves its author's marker to it
```
