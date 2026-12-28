# Playback

Playback says which Media Files a Media can start with, what a Screen plays before and after each one, and streams them in HLS: it makes their playlists from the tracks and Keyframes the [Library](library.md) saved, and ffmpeg makes their segments from the files while someone watches. ffmpeg also makes the Thumbnails that the seek bars show, and helps find the Markers of each video, ahead of playing. The [glossary](../glossary.md#playback) has its terms and rules, and [the Player](../playback/player.md) and [Streaming](../playback/streaming.md) describe both for Users and hosts.

## Play a Movie

Play plays the Media the User watches next, which the Content's [play state](watch-progress.md#play-what-comes-next) names: a Movie's or a Sports Event's own Media. At each press, the app asks for its Versions, the one to suggest first. With one, the Player opens on it. With several, the User picks one in a pop-up, and nothing else moves until they press Play there: another device goes on playing.

The Player's address only names the Media File, so a reload plays the same one without asking. It plays it through the User's [Playback Session](playback-sessions.md), and gets the URL of its stream, and where to start: where the User stopped in it, which [Watch Progress](watch-progress.md#save-a-position) saved. It plays once each time it opens, and never asks again while it plays. Its player then reads the master playlist, which is the User's: it names the Audio Tracks and Text Track Choices in their Locale and marks as the defaults the tracks that its URL names: their Preferred Audio Track and Preferred Text Track. It also lists the Forced Text Tracks, marked as HLS has it: TVs show the audio's by themselves while subtitles are off. The other Players do it from the answer, which names the one of each Audio Track. Everything below the master playlist belongs to the Media File, and every viewer shares it. The stream's URLs carry a token tied to the User's session, as players send no cookie or header.

The master playlist also says how fast a connection each Quality needs, so the player picks one and switches as the connection changes: the Original's comes from the bytes of video its Keyframes hold, which the import read, and a re-encoded Quality's from the rate ffmpeg encodes it at. Those rates scale from the Original's, so that a light file gets light copies: players order the Qualities by bandwidth, and a lower one that wouldn't be lighter than every Quality above it is left out.

```mermaid
sequenceDiagram
  actor User
  participant App as Web or mobile app
  participant Server
  participant Database

  User->>App: plays a Movie
  App->>Server: GET /api/media/{media_id}/versions
  Server->>Database: reads what the User last played of it, and the Media Files that hold its Parts
  Server-->>App: the Media Files it can start with, the one to suggest first
  opt several
    App->>User: shows them in a pop-up
    User->>App: picks one, and presses Play
  end
  App->>Server: PUT /api/me/playback-session, with the Media File
  Server->>Database: reads what it holds, its tracks, and where the User stopped
  Server-->>App: its stream URL, which names the tracks it starts on, and where to start
  App->>Server: GET …/stream/main.m3u8?token=…
  Server->>Database: finds the session's User, then the file's tracks, bit rates and Keyframes
  Server-->>App: the Qualities, Audio Tracks, Text Track Choices and Forced Text Tracks, in the User's Locale
  App->>Server: GET the playlists of a Quality, the default Audio Track and its subtitles
  Server->>Database: reads the file's Keyframes
  Server-->>App: every segment of each stream, cut on the Keyframes
```

## Play a TV Show, then move through its Episodes

Play on a TV Show plays the Episode the User watches next, which its play state names. The Player then plays one Media File at a time, whose answer names the ones before and after it: another Part of the same Media, else an Episode around. After a file of Episodes 1 and 2 comes Episode 3. When a released one is missing from the Library, the answer says so, and the Player stops before it rather than skip it.

Only the Player knows whether it opened or moved, so it says so: the first file it plays starts where the User stopped, and each one it moves to at its beginning. Moving to a file leaves the User's progress in it as it was, until the Player saves a new position.

Of several files that can come next, the server takes the closest to the one playing, so a TV Show stays in the Version the User picked, or follows what the Library has. The rules are in one place, `playback/versions.rs`, which saving a position reads too, to count how far the User is in a Media in several files.

The server also picks the tracks each file starts with: those in the languages of the last one, in the same Content, else the User's preferred ones. Nothing saves what the User picked: the Player sends the tracks of the last file with each move, and the stream URL names those that the server picked, which the master playlist marks as the defaults.

The Remote lists what plays next with the same rules: the server goes from each file to the one a Player would play after it. A Chromecast's master playlist leaves out the Qualities whose codecs it can't name, which Google's player would take for H.264, and lists the one the User picked alone, as that player can't be told to switch.

```mermaid
sequenceDiagram
  actor User
  participant App as Web or mobile app
  participant Server
  participant Database

  User->>App: plays a TV Show, and picks a Version of the Episode they watch next
  App->>Server: PUT /api/me/playback-session, with the Media File
  Server->>Database: reads the Episodes around it, and their Media Files
  Server-->>App: the Media File, and the ones before and after it
  Note over App: the countdown or the Media File ends, or the User asks for the next one
  App->>Server: PUT /api/screen/media-file, with the next Media File, from the beginning, and the tracks that played
  Server-->>App: the Media File, the tracks it starts on, in the same languages, and the ones before and after it
  App->>Server: GET …/stream/main.m3u8?token=…, with the tracks it starts on
  Server-->>App: the tracks, with those as the defaults
```

## Make the segments a player asks for

A segment exists once a player asks for it. The request serves it from the cache folder, or starts an ffmpeg run that makes about 2 minutes of that stream ahead of the player. A run starts one segment earlier than the one asked for and throws that segment away, so that the frames it keeps are the ones a run from anywhere else would make. A subtitle run makes its one 2-minute segment instead: text keeps no state from one to the next. The server deletes the segments it made over 30 minutes ago.

A run goes on while a viewer follows it: each User follows one run of video and one of audio, those that make what they last asked for. So a jump, another Quality or another video stops their last run, unless somebody else follows it or a request still waits for it. A request that a player drops stops nothing, as players give up on a slow segment, then ask for it again. A request waits for a run up to 4 segments behind, about 24 seconds of video: further behind, the server starts another where the viewer is.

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
  Server->>ffmpeg: starts a run at 299, and stops the one the User left
```

## Make the Thumbnails of every video

Every 5 minutes, a job looks for the videos without Thumbnails, and makes them one video at a time, the newest first. No table keeps track of them: a video has its Thumbnails when the data folder holds its folder, whose name says which version of the file they're from. So a new video, a changed file and a lost folder are the same case, and the job deletes the folders of no current video. An empty folder marks a video that ffmpeg couldn't read, which waits a day. A run stops starting videos after 25 minutes, and the next one goes on.

```mermaid
sequenceDiagram
  participant Server
  participant Database
  participant ffmpeg
  participant Data as Data folder

  loop every 5 minutes, a job
    Server->>Database: lists every video, with the size and time of its file
    Server->>Data: deletes the folders of no current video, and lists the others
    loop each video without a folder
      Server->>ffmpeg: starts it on the video, to read the Keyframes of its Default Video Track
      ffmpeg->>Data: writes sheets of 100 Thumbnails aside
      Server->>Data: moves them into the video's folder once they're all made
    end
  end
```

The Player and the Remote ask for a video's Thumbnails once, when it starts: `GET /api/media-files/{id}/thumbnails` gives the URLs of its sheets, which carry a stream token, or null until they're made.

## Find the Markers of every video

Every 5 minutes, another job looks for the Movies and TV Show Episodes whose Markers weren't searched, the season last added to first. It shares a queue with the one that makes Thumbnails, which runs one job at a time, so they never read the same disk at once.

A search is saved with the size and time of its file, so a new video and a changed file are the same case: a video without a current search. It reads the names of the chapters and, for an Episode, makes fingerprints of the audio at its beginning and its end, which the data folder keeps. Once a season's videos are searched, the job compares their fingerprints: what two Episodes share is their Intro or their Credits, if its place and its length are right. The search also names the season it was compared in, so a new Episode, or a match to another season, compares that season again without reading the other files.

A file that doesn't open waits for the next run. One that opens but can't be read, or only in part, is read again after a day, as for Thumbnails. What an earlier search of the same file found stays until a search reads it all.

```mermaid
sequenceDiagram
  participant Server
  participant Database
  participant ffmpeg as ffprobe and ffmpeg
  participant Data as Data folder

  loop every 5 minutes, a job
    Server->>Database: lists the videos of Movies and Episodes, with their searches
    loop each video without a current search
      Server->>ffmpeg: reads its chapters, and the audio of an Episode
      Server->>Data: writes the fingerprints of the audio
      Server->>Database: saves the search, and the Markers of the chapters
    end
    opt a season has a search that wasn't compared in it
      Server->>Data: reads the fingerprints of its Episodes
      Server->>Server: compares each Episode with those that follow
      Server->>Database: saves the Markers they share, except where a chapter gave one
    end
  end
```

The Player gets the Markers of a video with the rest of what it plays, offers to skip an Intro or a Recap, and counts down to the next Media File from the Credits.
