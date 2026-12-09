# Library

The Library holds the Media Files that Sources bring, with their Video, Audio and Text Tracks, their Subtitle Files, and the Parts of Media they hold. The [glossary](../glossary.md#library) has its terms and rules.

## Import Media Files

A [Media Import](sources.md#run-a-media-import) hands the Library the videos its Source lists, with what the Source says of their Movie, TV Show Episodes or Sports Event. The Library removes the Media Files that are gone, reads the new and changed videos with ffprobe, or all of them, finds the Media of each new one, and saves them as Media Files, with their tracks and Subtitle Files. A new video holds its Movie's Part, a Part of each TV Show Episode it has, or a Part of its Sports Event, such as a UFC event's Main Card. A changed video keeps its Parts. The refresh of [Content Requests](requests.md#follow-a-content-request) hands it the file of a Movie Radarr just downloaded, which it brings in the same way, without removing any Media File.

```mermaid
sequenceDiagram
  participant Server
  participant Database
  participant Filesystem
  participant TMDB
  participant Sportarr as sportarr.net

  opt a Media Import
    Server->>Database: deletes the Media Files the Source no longer lists, which are gone from disk
  end
  loop each batch of 20 videos
    Server->>Filesystem: checks each video, and reads the new and changed ones, or all of them, with ffprobe
    alt a Movie or TV Show Episodes
      Server->>TMDB: finds each new video's Movie or TV Show, and fetches it unless it was saved in the last 15 minutes
    else a Sports Event
      Server->>Sportarr: finds each new video's Sports Event, and fetches it unless it was saved in the last 15 minutes
    end
    Server->>Database: saves it, and reads a TV Show's Episodes, to find the video's among them
    Server->>Filesystem: reads the new and changed Subtitle Files, or all of them, with ffprobe
    Server->>Database: saves the batch as Media Files, with their tracks, the Parts they hold and their Subtitle Files
  end
```
