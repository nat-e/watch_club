# Activity Feed

The Activity Feed shows every User what the Users finished playing lately. It saves an event for each Media a User finishes, grouped by evening into entries, so that a binge makes one line. It doesn't know about playback: [Watch Progress](watch-progress.md) tells it when a User finishes a Media. The [glossary](../glossary.md#activity-feed) has its terms and rules.

## Add what a User finished

The Player goes on reporting positions during the end credits, so only the one that finishes the Media counts, at 90% or at its Credits. The event is saved in the same transaction as that position: if it was lost, no later position would add it. An entry takes in what its User finishes for 12 hours after it started, then moves to the top of the feed. Every open Home hears of it, and reloads.

```mermaid
sequenceDiagram
  participant App as Remy's Player
  participant Server
  participant Database
  participant Home as Home, in each User's apps

  App->>Server: PUT /api/me/playback-session/position, past 90% of an Episode or in its Credits
  Server->>Database: saves the Episode as watched
  alt Remy's latest entry started under 12 hours ago
    Server->>Database: adds the Episode to it, unless it holds it already
  else
    Server->>Database: starts an entry with the Episode
  end
  Server-->>App: done
  Server-)Home: a change, over the changes stream
  Home->>Server: GET /api/activity-feed
  Server->>Database: reads the latest entries, with 4 Contents each at most
  Server-->>Home: the first page
```

## Read the next page

The feed moves while a User reads it. So a page doesn't name the entry it ended with, which can move up or go away: its cursor holds that entry's place, and the next page starts below it. An entry that moved up meanwhile can come twice, and the apps keep the first.

```mermaid
sequenceDiagram
  actor User
  participant App as Web or mobile app
  participant Server
  participant Database

  User->>App: presses Show more
  App->>Server: GET /api/activity-feed?after=…, with the last page's cursor
  Server->>Database: reads the entries below that place
  Server-->>App: 8 more entries, and the next cursor when some are left
```
