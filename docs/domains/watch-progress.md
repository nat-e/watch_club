# Watch Progress

Watch Progress keeps what each User watched and where they stopped, and works out what they watch next and who watched a Content. It saves one row per User and Media, and a Content's progress, its Watchers and Continue Watching are worked out when they're read, so a TV Show's follow the Episodes that come out. The `watched_contents` view says which Contents each User has Watched, for the play state, the Watchers and Browse's Not watched filter. The [glossary](../glossary.md#watch-progress) has its terms and rules.

## Mark as watched

A User marks a whole Content from its page, and a season or an Episode from the TV Show's Episodes. The check changes at once, and goes back with a message when saving fails. The change then reaches the User's other devices over the [changes stream](../data-loading.md#the-changes-stream). Other Users see them among the Content's Watchers the next time they open its page or come back to the app. The mobile app works the same way.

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
  Web->>Server: GET the Content's play state, its Episodes' progress, its Watchers, and Continue Watching
  Other->>Server: GET the Content's play state, its Episodes' progress, its Watchers, and Continue Watching
```

## Save a position

The Player's app reports where the User is in a Media File every 10 seconds of video, so also after a jump of as much, as the Credits start, and when they pause, leave or hide the app. Only the Screen of their [Playback Session](playback-sessions.md) can. When it's a TV, the TV reports it over its own connection, and the server saves it the same way. [Playback](playback.md) knows which Media the file holds and which files play before and after it, so it turns that into a position in each Media, and Watch Progress saves it. From 90%, or from the Credits of its last file, the Media is watched and its position clears, and the [Activity Feed](activity-feed.md) gets it in the same transaction. The User's other devices only hear when it starts, passes 10%, is watched or brings a hidden Content back. Leaving the Player reloads the Content's progress once the last report is saved.

```mermaid
sequenceDiagram
  actor User
  participant App as Web or mobile app
  participant Server
  participant Database
  participant Other as The User's other devices

  User->>App: watches a video
  loop every 10 seconds of video, and when they pause, leave or hide the app
    App->>Server: PUT /api/me/playback-session/position
    Server->>Database: checks that this Player is the Screen
    Server->>Database: reads the Media the file holds, their Media Files, and where its Credits start
    Server->>Database: saves the position in each Media, and in the Activity Feed those just finished
    Server-->>App: done
  end
  Server-)Other: a change, when it starts, passes 10%, is watched or brings a hidden Content back
  Other->>Server: GET the Content's play state, its Episodes' progress, its Watchers, and Continue Watching
  User->>App: leaves the Player
  App->>Server: GET the Content's play state, its Episodes' progress, its Watchers, and Continue Watching
```

## Play what comes next

One call gives the buttons and the posters of a screen all they show: the play state of each Content. It puts two answers side by side, from domains that don't know each other. [Requests](requests.md) says whether the Content is in the Library, can be requested or can't, and Watch Progress how far the User got, and which Media they watch next. When that Media isn't in the Library, Play stays disabled and names it. A Book's is its Ebook, which it offers to [download](library.md#download-a-file).

```mermaid
sequenceDiagram
  actor User
  participant App as Web or mobile app
  participant Server
  participant Database

  User->>App: opens a TV Show's page
  App->>Server: GET /api/contents/play-state, for the Contents on the screen
  Server->>Database: reads whether each is in the Library, the Content Requests the User follows, and which apps have a Source if one is left to request
  Server->>Database: reads what the User watched of each, and finds the last Media they played or marked, or the one after it
  Server-->>App: in the Library, in progress, and S01E04 next, which they stopped in the middle of
  User->>App: presses Resume S01E04
  App->>Server: GET /api/media/{media_id}/versions
```

## Continue Watching

Home lists what the User is in the middle of. The server finds the Contents they watched in the last 90 days and didn't hide, then works out what comes next in each as the play state does, and keeps those with something to continue. The apps read the list again at each change of the User's progress. Hiding a Content only saves that it's hidden, and the next position saved in it brings it back.

```mermaid
sequenceDiagram
  actor User
  participant App as Web or mobile app
  participant Server
  participant Database
  participant Other as The User's other devices

  User->>App: opens Home
  App->>Server: GET /api/continue-watching
  Server->>Database: reads the Contents watched lately and not hidden
  Server->>Database: finds what comes next in each
  Server-->>App: the Contents, what's next in each, and the time left
  User->>App: hides one, which leaves at once
  App->>Server: PUT /api/contents/{content_id}/hidden-from-continue-watching
  Server->>Database: saves that it's hidden
  Server-)Other: a change, over the changes stream
  Server-->>App: done
```
