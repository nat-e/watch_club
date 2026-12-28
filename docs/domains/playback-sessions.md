# Playback Sessions

Playback Sessions says what each User is watching now, on one Screen at a time: a Player in a browser or on a phone, or a TV. Each Screen drives itself: it plays, pauses, picks the tracks and moves on to the next Media File, which [Playback](playback.md) names. The server remembers which Screen has the session, passes on what the Remote asks, and refuses what the others do. It never decides what a Screen shows. The [glossary](../glossary.md#playback-sessions) has its terms and rules.

It has no table. The server's memory has, for each User, the Screen that has the session, its connection, and what it last said it shows. After a restart, the Screens connect again by themselves, and the first one back has the session. Where the User stopped is in [Watch Progress](watch-progress.md).

Every Screen talks to the server the same way, under `/api/screen`, with a Screen token that it gets as the User plays or casts. The token names the Screen and the sign-in that it acts for, and opens nothing else. Those requests never read the session cookie, so a Chromecast can send them from its page, which is on another origin.

## Play, and control it from another device

The User's Play and the Screen's own moves are two requests. `PUT /api/me/playback-session` is the User who presses Play: it goes to the Screen that's already connected, else it plays on the device in hand. `PUT /api/screen/media-file` is the Screen that moves on, at the end of a video or when it's told to. The server refuses it from any other Screen, so a Player that just lost the session can't start its next Episode, nor take the session back.

A Player opens a WebSocket once its first video loads, and a Chromecast at once, to hear what to play. Each keeps it from one Media File to the next. It says what it shows as it plays, pauses, seeks or changes tracks, and the Remote moves the position on in between. The Remote only offers what the Screen says it can play.

The video never needs the socket: playing, moving on and saving the position go over HTTP. A proxy that blocks WebSockets only loses the Remote, casting and Watching Now.

```mermaid
sequenceDiagram
  actor User
  participant Phone as Player on the phone
  participant Server
  participant Database
  participant Laptop as Remote on the laptop

  User->>Phone: plays an Episode
  Phone->>Server: PUT /api/me/playback-session, with its own ID and name
  Server->>Database: reads what the Media File holds, where the User stopped, and the files around
  Server-->>Phone: what to play, and a Screen token
  Phone->>Server: GET /api/screen?token=…, which opens a WebSocket
  Phone->>Server: shown: its Media File, position and tracks
  Server-)Laptop: a change, over the changes stream
  Laptop->>Server: GET /api/me/playback-session
  Server-->>Laptop: what the phone shows, and where it is now
  User->>Laptop: pauses
  Laptop->>Server: POST /api/me/playback-session/commands
  Server-->>Phone: command: pause
  Phone->>Server: shown: paused
  Server-)Laptop: a change
  User->>Laptop: plays a Movie
  Laptop->>Server: PUT /api/me/playback-session
  Server->>Database: checks that the Media File can play
  Server-->>Phone: command: open the Movie
  Server-->>Laptop: it plays on the phone, so the laptop opens the Remote
  Phone->>Server: PUT /api/screen/media-file
  Server-->>Phone: what to play
```

## Lose the session

Watch here is a Play that takes over: the server hands out the position and the tracks that the other Screen last said it shows. That one hears `released` on its socket, or gets a 409 to its next request when the socket is blocked. Whichever comes first, it stops for good. A phone that was locked connects again as it wakes up, and hears it then.

Stop ends the connection at once, so a Play right after it plays on the device in hand. The Screen can't come back until the User plays on it again, but it can still save where it stopped.

The server checks at each message that the device is still signed in, and says `released` once it isn't. It also pings each Screen every 15 seconds, and counts it as gone after 30 seconds of silence. A page that reloads keeps its ID, so it's the same Screen, and a newer connection of a Screen releases the older one: a duplicated tab stops the first one, rather than fight for the session.

```mermaid
sequenceDiagram
  actor User
  participant Laptop
  participant Server
  participant Phone as Player on the phone

  User->>Laptop: Watch here
  Laptop->>Server: PUT /api/me/playback-session, with take_over
  Server-->>Phone: released
  Server-->>Laptop: what to play, from the same second, with the same tracks
  Phone->>User: stops, and says "Playing somewhere else"
  opt its socket is blocked
    Phone->>Server: PUT /api/screen/position
    Server-->>Phone: refused, as it plays somewhere else
  end
```

## Cast to a TV

A cast makes a new Screen, which takes over from the Player, then opens what it showed. The app asks for the TV's Screen token, and sends it to WatchClub's receiver page on the TV, over Google Cast. The page then talks to the server itself, so the device that cast can leave. The server keeps what the Player showed for 30 seconds, and nothing changes until the TV connects: a cast that fails leaves the Player as it was. After that, a Chromecast is like any other Screen.

Google Cast opens a page at the fixed address of a Cast app, which each Instance can't register for itself. So every Instance shares the receiver page, `cast_receiver/index.html`, which GitHub Pages publishes from the latest release. Development builds use a test Cast app, whose page comes from `main`. It holds nothing of an Instance: it runs the TV's code of the one that casts, `apps/web/src/tv`, which can change with each release. The page can't: it has to work with older Instances too.

```mermaid
sequenceDiagram
  participant App as Player
  participant TV
  participant Server
  participant Database

  App->>Server: POST /api/me/playback-session/cast, with what it shows
  Server->>Database: checks that the Media File can play
  Server-->>App: a Screen token for the TV
  App->>TV: the Instance's address and the token, over Google Cast
  TV->>Server: GET /api/screen?token=…, which opens a WebSocket
  Server->>Database: finds who signed in on the device that cast
  alt this Player still has the session, within 30 seconds
    Server-->>App: released: it opens the Remote
    Server-->>TV: command: open what the Player showed, from the same second
    TV->>Server: PUT /api/screen/media-file
    Server-->>TV: what to play, and what's next
    TV->>Server: shown
    loop until nothing follows, or the next Episode is missing
      Note over TV: the video ends
      TV->>Server: PUT /api/screen/media-file, with what's next
      Server-->>TV: what to play, and what's next
    end
  else another Screen has the session, or it's too late
    Server-->>TV: released: it closes
  end
```

## Watching Now

Home shows each User what everyone is playing, themselves first: those whose Screen is connected and isn't paused. The server knows it from what the Screens show, so a User appears as they play, and leaves as they pause, close the Player or lock their phone. A User whose socket is blocked doesn't show. The apps only read the list again when it changes.

```mermaid
sequenceDiagram
  participant Remy as Remy's Screen
  participant Server
  participant Database
  participant Lea as Lea's Home

  Remy->>Server: shown: an Episode, playing
  Server-)Lea: a change
  Lea->>Server: GET /api/watching-now
  Server->>Database: reads the User, the Content and the Episodes
  Server-->>Lea: what Remy watches, but not where he is in it
  Remy->>Server: shown: paused
  Server-)Lea: a change
  Lea->>Server: GET /api/watching-now
```
