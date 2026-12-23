# Playback Sessions

Playback Sessions says what each User is watching now, on one Screen at a time. Players play through it, and only the one that is the Screen saves where the User is. It saves one row per User, without a history: what they watched is in [Watch Progress](watch-progress.md). The [glossary](../glossary.md#playback-sessions) has its terms and rules.

## Play on another device

Each Player makes up its own ID when it opens, and keeps it until it closes, whichever Media it moves to. It plays once for each Media, and never by itself again: a laptop that wakes up doesn't take the session back from the phone. A Player hears over the [changes stream](../data-loading.md#the-changes-stream) that the session moved, then reads which Screen has it. Until it stops, the server refuses the positions it reports, so they can't replace those of the new Screen. A refusal also makes it read the session, in case the stream is down.

```mermaid
sequenceDiagram
  actor User
  participant Laptop as Player on the laptop
  participant Server
  participant Database
  participant Phone as Player on the phone

  User->>Phone: plays an Episode
  Phone->>Server: PUT /api/me/playback-session, with its own ID
  Server->>Database: reads what the Episode plays, and where the User stopped
  Server->>Database: makes the phone's Player the Screen
  Server-)Laptop: a change, over the changes stream
  Server-->>Phone: the Media Files to play, and where to start
  Laptop->>Server: GET /api/me/playback-session
  Server-->>Laptop: another Player is the Screen
  Laptop->>User: stops, and says "Playing somewhere else"
  opt it reports its position before it stops
    Laptop->>Server: PUT /api/me/playback-session/position
    Server->>Database: reads which Player is the Screen
    Server-->>Laptop: refused, as it plays somewhere else
  end
```
