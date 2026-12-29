# Library

The Library holds the Media Files that Sources bring, with their Video, Audio and Text Tracks, the Keyframes of their video, their Subtitle Files, and the Parts of Media they hold. The [glossary](../glossary.md#library) has its terms and rules.

## Import Media Files

A [Media Import](sources.md#run-a-media-import) hands the Library the files its Source lists, with what the Source says of their Movie, TV Show Episodes, Sports Event or Book. The Library removes the Media Files that are gone, reads the new and changed videos with ffprobe, or all of them, finds the Media of each new file, and saves them as Media Files, with their tracks, Keyframes and Subtitle Files. Reading a video reads the Keyframes the Player cuts it on from the index its file keeps of them, in a few reads: an MKV's Cues, an MP4's sample tables or an AVI's index. The rare video without an index or a duration is set aside until every other file is saved. ffprobe then reads it whole, for its frames, unless its file changed in the last 5 minutes, reading it failed in the last 24 hours, or the import has run for 25 minutes: the video then waits for a later import. A new video holds its Movie's Part, a Part of each TV Show Episode it has, or a Part of its Sports Event, such as a UFC event's Main Card. An ebook isn't read, and holds its Book's Ebook. A changed file keeps its Parts. The refresh of [Content Requests](requests.md#follow-a-content-request) hands it the files that an Automation App just downloaded, which it brings in the same way, without removing any Media File or reading any video whole.

```mermaid
sequenceDiagram
  participant Server
  participant Database
  participant Filesystem
  participant TMDB
  participant Sportarr as sportarr.net
  participant Hardcover

  opt a Media Import
    Server->>Database: deletes the Media Files the Source no longer lists, which are gone from disk
  end
  loop each batch of 20 files
    Server->>Filesystem: checks each file, and reads the new and changed videos, or all of them, with ffprobe, then their Keyframes from their index
    alt a Movie or TV Show Episodes
      Server->>TMDB: finds each new video's Movie or TV Show, and fetches it unless it was saved in the last 15 minutes
    else a Sports Event
      Server->>Sportarr: finds each new video's Sports Event, and fetches it unless it was saved in the last 15 minutes
    else a Book
      Server->>Hardcover: finds each new ebook's Book by its title and author, and fetches it unless it was saved in the last 15 minutes
    end
    Server->>Database: saves it, and reads a TV Show's Episodes, to find the video's among them
    opt a video
      Server->>Filesystem: reads its new and changed Subtitle Files, or all of them, with ffprobe
    end
    Server->>Database: saves the batch as Media Files, with their tracks and Keyframes, the Parts they hold and their Subtitle Files
  end
  loop each video without an index or a duration, in a Media Import
    Server->>Filesystem: reads the whole video with ffprobe
    Server->>Database: finds its Media and saves it, as above
  end
```

## Browse the Library

A User looks through the Library's Content of one Content Type, filtered and sorted. The Not watched filter leaves out what the User has Watched, as [Watch Progress](watch-progress.md) defines it, and Recommended by friends keeps only what other Users recommended to them, as [Conversations](conversations.md) defines it. Each page starts after the last Content of the page before, whose place in the order the server reads itself. Each poster shows who recommended the Content to the User, which comes with the page, and a badge once the User started it. Pointing at it, or a first tap on a touch screen, shows its title, its details and the Play or Request button. The app reads the badges and the buttons for the whole page in one call, as [data loading](../data-loading.md) describes. The web app's URL holds the filters and the sort. It keeps the pages loaded in its cache for 4 hours, so Back lands on the same poster, while a reload starts from the first page.

Home shows the latest Content to join the Library, of every Content Type, and [My Requests](requests.md#follow-a-content-request) the Content that is ready, with the same posters, which each reads in one call of its own.

```mermaid
sequenceDiagram
  actor User
  participant App as Web or mobile app
  participant Server
  participant Database

  User->>App: opens Browse, picks a Content Type, filters and a sort
  App->>Server: GET /api/library
  Server->>Database: reads the first 40 Contents of the type in the Library that match, in the sort's order
  Server->>Database: reads who recommended the page's Contents to the User
  Server-->>App: the page, and the Content the next page starts after
  App->>Server: GET /api/contents/play-state, for the page's Contents
  User->>App: scrolls to the end
  App->>Server: GET /api/library?after={last Content}
  User->>App: opens the filters
  App->>Server: GET /api/library/filter-choices
  Server->>Database: reads the genres, decades and original languages of the type's Content in the Library
```

## Fix a Media File

The Instance Administrator looks through every Media File in the Media Browser, 20 at a time, and matches an Unmatched or wrongly matched file by hand. The web app finds the Content with the search and opens it, which saves it, then sends the Media the file holds. The server replaces the file's Parts with the first Part of each, in one transaction that takes its turn with the Source's import batches. Imports only match new files, so they keep it.

A [Track Correction](../glossary.md#library) is saved next to what the track's file says, which the dialog shows and can go back to. The Player, Versions and Downloads use the corrected details. An import that reads the file again replaces its tracks, and carries their corrections over, unless another file took its place.

Removing a file deletes its Media File, and the next import brings it back, matched again.

```mermaid
sequenceDiagram
  actor Admin as Instance Administrator
  participant Web as Web app
  participant Server
  participant Database
  participant TMDB

  Admin->>Web: opens the Media Browser, and shows only the Unmatched files
  Web->>Server: GET /api/media-files?unmatched=true
  Server->>Database: counts the files that match, then reads 20 of them, with their tracks and Parts
  Admin->>Web: matches a file, and searches for its TV Show
  Web->>Server: GET /api/search
  Server->>TMDB: searches
  Admin->>Web: picks the TV Show
  Web->>Server: GET /api/contents/tv_show/{external_id}, then GET /api/contents/{id}/media
  Server->>TMDB: fetches the TV Show and its Episodes, unless they're saved
  Admin->>Web: ticks two Episodes, and matches
  Web->>Server: PUT /api/media-files/{id}/media
  Server->>Database: replaces the file's Parts with the first Part of each Episode, at once
  Admin->>Web: corrects the language of its audio
  Web->>Server: PUT /api/media-files/{id}/audio-tracks/{track_id}/correction
  Server->>Database: saves the language, unless it's the one the file says
```

## Download a file

Any User saves the video of a Movie, a TV Show Episode or a Sports Event, or the ebook of a Book, to their device, as it is on disk. At each press, the app asks for every Media File that holds a Part of it, not only the ones [Play](playback.md#play-a-movie) can start with: both files of a UFC event, such as its Prelims and its Main Card, or a Book's EPUB and PDF. With one, the download starts. With several, the User picks among them. A Book's are always shown, in the pop-up of [Read](kindles.md#send-a-book), which can also send them to a Kindle.

A phone's browser does the download, not the app, so its URL carries the same token as a stream's: it only opens that file, and stops working when the User signs out. An interrupted download goes on from where it stopped, unless the file changed: the browser then gets the whole new one. Stopping the server interrupts the downloads in progress.

```mermaid
sequenceDiagram
  actor User
  participant App as Web or mobile app
  participant Browser
  participant Server
  participant Database
  participant Filesystem

  User->>App: presses Download, or Read for a Book
  App->>Server: GET /api/media/{media_id}/downloads
  Server->>Database: reads the Media Files that hold its Parts, and what tells them apart
  Server-->>App: the files, each with its download URL
  opt several, or a Book's
    App->>User: shows them
    User->>App: picks one
  end
  App->>Browser: opens its URL
  Browser->>Server: GET /api/media-files/{media_file_id}/download?token=…
  Server->>Database: finds the session's User, then the file's Source and path
  Server->>Filesystem: opens the file
  Server-->>Browser: the file, to save under its own name
  opt interrupted
    Browser->>Server: the same, from the byte it stopped at
    Server-->>Browser: the rest, or the whole file if it changed
  end
```
