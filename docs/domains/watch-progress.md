# Watch Progress

Watch Progress keeps what each User watched, and works out what they watch next. It saves one row per User and Media, and a Content's progress is worked out when it's read, so a TV Show's follows the Episodes that come out. The [glossary](../glossary.md#watch-progress) has its terms and rules.

## Mark as watched

A User marks a whole Content from its page, and a season or an Episode from the TV Show's Episodes. The check changes at once, and goes back with a message when saving fails. The change then reaches the User's other devices over the [changes stream](../data-loading.md#the-changes-stream). The mobile app works the same way.

```mermaid
sequenceDiagram
  actor User
  participant Web as Web app
  participant Server
  participant Database
  participant Other as The User's other devices

  User->>Web: marks a season as watched
  Web->>Server: PUT /api/contents/{content_id}/watched
  Server->>Database: looks for the season in the TV Show
  Server->>Database: saves its released Episodes as watched, now
  Server-)Other: a change, over the changes stream
  Server-->>Web: done
  Web->>Server: GET the Content's play state, and its Episodes' progress
  Other->>Server: GET the Content's play state, and its Episodes' progress
```

## Play what comes next

One call gives the buttons and the posters of a screen all they show: the play state of each Content. It puts two answers side by side, from domains that don't know each other. [Requests](requests.md) says whether the Content is in the Library or can be requested, and Watch Progress how far the User got, and which Media they watch next. When that Media isn't in the Library, Play stays disabled and names it.

```mermaid
sequenceDiagram
  actor User
  participant App as Web or mobile app
  participant Server
  participant Database

  User->>App: opens a TV Show's page
  App->>Server: GET /api/contents/play-state, for the Contents on the screen
  Server->>Database: reads whether each is in the Library, and the Content Requests the User follows
  Server->>Database: reads what the User watched of each, and finds the Media after the last they marked
  Server-->>App: in the Library, in progress, and S01E04 next, which is in the Library
  User->>App: presses Play S01E04
  App->>Server: GET /api/media/{media_id}/playback
```
