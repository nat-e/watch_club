# Playback

Playback says what the Player or a TV plays for a Media, and streams its Media Files in HLS: it makes their playlists from the tracks and Keyframes the [Library](library.md) saved, and ffmpeg makes their segments from the files while someone watches. The [glossary](../glossary.md#playback) has its terms and rules, and [the Player](../playback/player.md) and [Streaming](../playback/streaming.md) describe both for Users and hosts.

## Play a Movie

Play opens the Player on the Media the User watches next, which the Content's [play state](watch-progress.md#play-what-comes-next) names: a Movie's or a Sports Event's own Media. The Player plays it through the User's [Playback Session](playback-sessions.md), and gets the Media File with the URL of its stream, and where the User stopped in it, which [Watch Progress](watch-progress.md#save-a-position) saved. It plays once each time it opens, and never asks again while it plays. Of several copies, the one the User last played plays again. Its player then reads the master playlist, which is the User's: it names the Audio Tracks and Text Track Choices in their Locale and marks their Preferred Audio Track and Preferred Text Track as the defaults. Everything below the master playlist belongs to the Media File, and every viewer shares it. The stream's URLs carry a token tied to the User's session, as players send no cookie or header.

The master playlist also says how fast a connection each Quality needs, so the player picks one and switches as the connection changes: the Original's comes from the bytes of video its Keyframes hold, which the import read, and a re-encoded Quality's from the rate ffmpeg encodes it at. Those rates scale from the Original's, so that a light file gets light copies: players order the Qualities by bandwidth, and a lower one that wouldn't be lighter than every Quality above it is left out.

```mermaid
sequenceDiagram
  actor User
  participant App as Web or mobile app
  participant Server
  participant Database

  User->>App: plays a Movie
  App->>Server: PUT /api/me/playback-session
  Server->>Database: reads what the User last played of it, its Parts and the Media Files that hold them
  Server-->>App: the Media File to play, with its stream URL and where to start
  App->>Server: GET …/stream/main.m3u8?token=…
  Server->>Database: finds the session's User, then the file's tracks, bit rates and Keyframes
  Server-->>App: the Qualities, Audio Tracks and Text Track Choices, in the User's Locale
  App->>Server: GET the playlists of a Quality, the default Audio Track and its subtitles
  Server->>Database: reads the file's Keyframes
  Server-->>App: every segment of each stream, cut on the Keyframes
```

## Play a TV Show, then move through its Episodes

Play on a TV Show opens the Episode the User watches next, which its play state names. What the Player plays then holds the Episodes around it: the one before it, and the next one the Media Files playing don't hold, so that after a file of Episodes 1 and 2 comes Episode 3. When a released one is missing from the Library, the answer says so, and the Player stops before it rather than skip it. The Player streams the next Media File from what it already has, and plays an Episode as it did the first one.

A TV gets one Media File at a time, so the server reads the same answer for it, one Media after the other, to list what [plays next](playback-sessions.md#control-the-tv). It also picks the tracks each file starts with: those in the languages of the last one, in the same Content, else the User's preferred ones. A TV's master playlist leaves out the Qualities whose codecs it can't name, which Google's player would take for H.264, and lists the one the User picked alone, as that player can't be told to switch.

```mermaid
sequenceDiagram
  actor User
  participant App as Web or mobile app
  participant Server
  participant Database

  User->>App: plays a TV Show, whose play state named the Episode they watch next
  App->>Server: PUT /api/me/playback-session
  Server->>Database: reads its Media Files, then the Episodes around it
  Server-->>App: the Media Files to play, and the Episodes before and after
  Note over App: a Media File ends, or the User asks for the next one
  App->>Server: PUT /api/me/playback-session, with the next Episode
  Server-->>App: its Media Files, and the Episodes around it
```

## Make the segments a player asks for

A segment exists once a player asks for it. The request serves it from the cache folder, or starts an ffmpeg run that makes about 2 minutes of that stream and keeps going while the player watches. A run starts one segment earlier than the one asked for and throws that segment away, so that the frames it keeps are the ones a run from anywhere else would make. A subtitle run makes its one 2-minute segment instead: text keeps no state from one to the next. The server deletes the segments it made over 30 minutes ago.

```mermaid
sequenceDiagram
  participant App as Web or mobile app
  participant Server
  participant ffmpeg
  participant Cache as Cache folder

  App->>Server: GET …/video/{track}/original/12.m4s?token=…
  Server->>Cache: looks for the segment
  Server->>ffmpeg: starts a run at segment 11, for about 2 minutes of video
  ffmpeg->>Cache: writes the segments into the run's folder
  ffmpeg-->>Server: names each segment it finishes
  Server->>Cache: moves it into the stream's folder
  Server-->>App: segment 12
  App->>Server: GET …/13.m4s, then 14.m4s…
  Server-->>App: from the cache, which the run filled ahead
  App->>Server: GET …/300.m4s, after a seek
  Server->>ffmpeg: starts a run at 299
```
