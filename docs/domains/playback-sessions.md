# Playback Sessions

Playback Sessions says what each User is watching now, on one Screen at a time: a Player or a TV. Players play through it, and only the Screen saves where the User is. Both play one Media File at a time, and [Playback](playback.md) names the next one. A Player moves to it by itself, while the server moves a TV. The Remote controls a TV, or a Player in a browser. It saves one row per User, without a history: what they watched is in [Watch Progress](watch-progress.md). The [glossary](../glossary.md#playback-sessions) has its terms and rules.

The row says what a TV plays, and the server's memory which TVs and Players are connected, with what those Players show. A User is on a TV while the one in their row is connected. The server's memory also has who is [Watching Now](#watching-now).

## Play on another device

Each Player makes up its own ID when it opens, and keeps it until it closes, whichever Media File it moves to. It plays once for each Media File, and never by itself again: a laptop that wakes up doesn't take the session back from the phone. A Player hears over the [changes stream](../data-loading.md#the-changes-stream) that the session moved, then reads which Screen has it. Until it stops, the server refuses the positions it reports, so they can't replace those of the new Screen. A refusal also makes it read the session, in case the stream is down.

```mermaid
sequenceDiagram
  actor User
  participant Laptop as Player on the laptop
  participant Server
  participant Database
  participant Phone as Player on the phone

  User->>Phone: plays an Episode, in the Version they picked
  Phone->>Server: PUT /api/me/playback-session, with its own ID
  Server->>Database: reads what the Media File holds, where the User stopped, and the files around
  Server->>Database: makes the phone's Player the Screen
  Server-)Laptop: a change, over the changes stream
  Server-->>Phone: the phone's own ID, the Media File, and where to start
  Laptop->>Server: GET /api/me/playback-session
  Server-->>Laptop: another Player is the Screen
  Laptop->>User: stops, and says "Playing somewhere else"
  opt it reports its position before it stops
    Laptop->>Server: PUT /api/me/playback-session/position
    Server->>Database: reads which Player is the Screen
    Server-->>Laptop: refused, as it plays somewhere else
  end
```

## Cast to a TV

The app asks for a TV token, and sends it to WatchClub's receiver page on the TV, over Google Cast. The page then talks to the server itself, over a WebSocket, so the device that cast can leave. The token holds what the Player showed, sealed, so nothing changes until the TV connects: a cast that fails leaves the Player as it was. It lets the TV take over for 30 seconds, then only come back.

Google Cast opens a page at the fixed address of a Cast app, which each Instance can't register for itself. So every Instance shares the receiver page, `cast_receiver/index.html`, which GitHub Pages publishes from the latest release. Development builds use a test Cast app, whose page comes from `main`. It holds nothing of an Instance: it runs the TV's code of the one that casts, `apps/web/src/tv`, which can change with each release. The page can't: it has to work with older Instances too.

The TV is refused once the User plays on another Screen, and stops when they do so while it connects. The socket opens even then, to say so: a browser can't tell a refusal from a server that restarts, and would try again forever. A TV that lost its connection has 2 minutes to come back.

```mermaid
sequenceDiagram
  participant App as Player
  participant TV
  participant Server
  participant Database

  App->>Server: POST /api/me/playback-session/cast, with what it shows
  Server->>Database: checks that this Player is the Screen, and what it plays
  Server-->>App: a TV token
  App->>TV: the Instance's address and the token, over Google Cast
  TV->>Server: GET /api/tv?token=…, which opens a WebSocket
  Server->>Database: finds who signed in on the device that cast
  alt this Player is still the Screen, or this TV was within 2 minutes
    Server->>Database: makes the TV the Screen
    Server-->>TV: state: what to play, and from where
    Server-)App: a change, over the changes stream
    TV->>Server: streams the video, as a Player does
  else another Screen has the session, or the token is too old
    Server-->>TV: stop
  end
```

## Control the TV

Any device of the User shows what the TV plays, and controls it. Play, pause and seek go to the TV, which reports what it did: only the TV knows where it is. The server follows the other commands itself, such as another audio track, and tells the TV what it plays now. Play in any Player does the same while the User is on a TV: the answer names the TV as the Screen, and the Player opens the Remote. When the User changes Prefer SDH or their Locale, the server also updates the TV right away: its subtitles stay in the same language, SDH or not as they now prefer.

The TV reports its position every 10 seconds, paused or not. Each report that changes something reaches the User's devices, which move the position on by themselves in between. The server checks at each report that the device that cast is still signed in, and stops the TV once it isn't. It also pings the TV every 15 seconds, and counts it as gone after 30 seconds of silence.

At the end of a Media File, the TV says so every 10 seconds until the server answers, in case the connection is lost. The server saves it as played to its end, then plays the next one, which [Playback](playback.md) names, from its beginning. An item picked in Up next starts at its beginning too. The session ends when there's none.

```mermaid
sequenceDiagram
  actor User
  participant Remote as Remote, on any device
  participant Server
  participant Database
  participant TV

  User->>Remote: pauses
  Remote->>Server: POST /api/me/playback-session/commands
  Server-->>TV: pause
  TV->>Server: its position, paused
  Server->>Database: saves both, and the Watch Progress when the TV moved
  Server-)Remote: a change, over the changes stream
  Remote->>Server: GET /api/me/playback-session
  User->>Remote: picks another audio track
  Remote->>Server: POST /api/me/playback-session/commands
  Server->>Database: checks that the Media File has the track, and saves it
  Server-->>TV: state: the same Media File, with that track
  TV->>Server: the Media File ended
  Server->>Database: saves the Watch Progress, then finds what plays next
  alt a Media File follows
    Server->>Database: saves it, at its beginning, with its tracks in the same languages
    Server-->>TV: state: the next Media File
  else nothing follows, or the next Episode is missing
    Server->>Database: ends the session
    Server-->>TV: stop
  end
```

## Control a Player in a browser

A web Player opens a WebSocket once its first video loads, and keeps it from one Media File to the next. It still drives itself: the server only forwards what the Remote asks, and remembers in memory what the Player last said it shows. The Player says so when it plays, pauses, seeks or changes tracks, and the Remote moves the position on in between. It saves the Watch Progress as before, over HTTP, so a blocked socket only loses the Remote.

The server checks at each report that the Player is still the Screen and its browser still signed in, else it says `stop`. It does so too as soon as another Screen takes over, and to a Player that comes back too late. As with a TV, it counts one as gone after 30 seconds of silence, and the Player connects again by itself.

```mermaid
sequenceDiagram
  actor User
  participant Laptop as Player on the laptop
  participant Server
  participant Phone as Remote on the phone

  Laptop->>Server: GET /api/player?screen_id=…, which opens a WebSocket
  Laptop->>Server: shown: its Media File, position and tracks, as "Chrome on Mac"
  Server-)Phone: a change, over the changes stream
  Phone->>Server: GET /api/me/playback-session
  Server-->>Phone: what the Player shows, and where it is now
  User->>Phone: pauses
  Phone->>Server: POST /api/me/playback-session/commands
  Server-->>Laptop: command: pause
  Laptop->>Server: shown: paused
  Server-)Phone: a change
  alt Watch here
    Phone->>Server: PUT /api/me/playback-session
    Server-->>Laptop: stop, which closes the socket
    Server-)Laptop: a change, over the changes stream
    Laptop->>User: says "Playing somewhere else", as in Play on another device
  else the tab closes
    Server-)Phone: a change, and the Remote has nothing to control
  end
```

## Watching Now

Home shows each User what the others are playing. The table can't say it: a Player's row has no Media File, and stays after the Player closes. So the server remembers what each Screen last saved a position in, and when, in memory, and a restart only empties the list until the next ones, within about 10 seconds. A User leaves one minute after their last position: closing the Player, a crash and a lost network all look the same. The apps only read the list again when it changes.

```mermaid
sequenceDiagram
  participant Remy as Remy's Player or TV
  participant Server
  participant Database
  participant Lea as Lea's Home

  loop every 10 seconds of video
    Remy->>Server: its position
    Server->>Database: saves it
  end
  Server-)Lea: a change, at the first position and at each new Media File
  Lea->>Server: GET /api/watching-now
  Server->>Database: reads the User, the Content and the Episodes
  Server-->>Lea: what Remy watches, but not where he is in it
  Note over Remy,Server: a minute without a position
  Server-)Lea: a change
  Lea->>Server: GET /api/watching-now
```
