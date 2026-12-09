# Library

The Library holds the Media Files that Sources bring, with their Video, Audio and Text Tracks, the Keyframes of their video, their Subtitle Files, and the Parts of Media they hold. The [glossary](../glossary.md#library) has its terms and rules.

## Import Media Files

A [Media Import](sources.md#run-a-media-import) hands the Library the files its Source lists, with what the Source says of their Movie, TV Show Episodes, Sports Event or Book. The Library removes the Media Files that are gone, reads the new and changed videos with ffprobe, or all of them, finds the Media of each new file, and saves them as Media Files, with their tracks, Keyframes and Subtitle Files. Reading a video reads the Keyframes the Player cuts it on from the index its file keeps of them, in a few reads: an MKV's Cues, an MP4's sample tables or an AVI's index. A video that indexes none is skipped, like one ffprobe can't read. A new video holds its Movie's Part, a Part of each TV Show Episode it has, or a Part of its Sports Event, such as a UFC event's Main Card. An ebook isn't read, and holds its Book's Ebook. A changed file keeps its Parts. The refresh of [Content Requests](requests.md#follow-a-content-request) hands it the file of a Movie Radarr just downloaded, which it brings in the same way, without removing any Media File.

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
```

## Browse the Library

A User looks through the Library's Content of one Content Type, filtered and sorted. Each page starts after the last Content of the page before, whose place in the order the server reads itself. The web app's URL holds the filters, the sort and the number of pages loaded, which it loads again on Back and reload, so the User lands on the same poster.

```mermaid
sequenceDiagram
  actor User
  participant App as Web or mobile app
  participant Server
  participant Database

  User->>App: opens Browse, picks a Content Type, filters and a sort
  App->>Server: GET /api/library
  Server->>Database: reads the first 60 Contents of the type in the Library that match, in the sort's order
  Server-->>App: the page, and the Content the next page starts after
  User->>App: scrolls to the end
  App->>Server: GET /api/library?after={last Content}
  User->>App: opens the filters
  App->>Server: GET /api/library/filter-choices
  Server->>Database: reads the genres, decades and original languages of the type's Content in the Library
```
