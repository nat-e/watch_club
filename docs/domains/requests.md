# Requests

Requests lets Users ask for a Content that isn't in the Library: the Radarr, Sonarr, Sportarr or Chaptarr Sources download it, and the Users who want it follow it in My Requests until it's ready. The [glossary](../glossary.md#requests) has its terms and rules.

## Request Content

A User requests a Content from its page, while the Instance has a Source of the app that downloads its type: without one, Request is disabled and says why, and the server refuses the request. The same goes for a Content that isn't Open Content, unless the host set `ALLOW_REQUEST_ALL_CONTENT` to `true`. The User becomes a Request Subscriber of its Content Request, which the first User to request it creates. A new Content Request queues a job that asks every Radarr Source to download the Movie, every Sonarr Source the whole TV Show, every Sportarr Source the Sports Event, or every Chaptarr Source the Book's ebook, and tries again for about a day when one fails, such as when Sonarr doesn't know the TV Show yet, or while Chaptarr prepares a new author. Sonarr finds the TV Show by its TMDB ID. Sportarr needs a Sports Event's league, sport and time, which the job reads at sportarr.net, once for all the Sources: it adds the league without monitoring its other events, then searches for each Part of an event that has started. Chaptarr lists every Book of its authors, so it monitors and searches for a requested Book it lists without a file. The mobile app works the same way.

```mermaid
sequenceDiagram
  actor User
  participant Web as Web app
  participant Server
  participant Database
  participant SportarrNet as sportarr.net
  participant Apps as Radarr, Sonarr, Sportarr or Chaptarr

  User->>Web: opens the page of a Movie that isn't in the Library
  Web->>Server: GET /api/contents/play-state, for the Contents on the screen
  Server->>Database: reads whether each Content is in the Library, the Content Requests the User follows, and which apps have a Source
  Server-->>Web: Requestable, so the page shows Request
  User->>Web: requests the Movie
  Web->>Server: PUT /api/me/requests/{content_id}
  Server->>Database: checks that the Movie is still Requestable
  Server->>Database: creates the Content Request unless there's one, and makes the User a Request Subscriber
  Server->>Database: queues a job, for a new Content Request
  Server-->>Web: done, then the page shows the Content Request Status
  opt the job, for a Sports Event
    Server->>SportarrNet: reads its league, sport and time
  end
  loop the job, for each Source of the app without a Source Request for the Content
    Server->>Apps: adds the Content and searches for it, unless the app has it
    Server->>Database: saves the Source Request, with the app's ID of the Content
  end
```

## Follow a Content Request

Every 30 seconds, a job brings the Content Requests up to date. It asks each Source about all its requested Content at once, and saves what it shows of their downloads. When an app no longer has a Content, the job asks it once more, after checking that the app itself answers, as a reverse proxy can answer 404 to everything while the app restarts. It then saves that the Source Request is Deleted, and stops following it: the Content Request then reads as if that Source had no download. Then it brings in the files the app has of that Content, all of the Source's together: a Movie's or a Book's once downloaded, and a TV Show's episodes or a Sports Event's Parts at each check until Sonarr has every aired episode it monitors, or Sportarr every Part it monitors but the Post Show, as the import skips the files it has already. Last, it completes the Content Requests that a Source downloaded, whose Content has Media Files: Content that came in another way, such as from a folder, doesn't complete them. When a file fails to come in, the next check tries again, or the next [Media Import](sources.md#run-a-media-import) of its Source once the download is done. Each step that changes what a Content offers publishes a change, which the apps' changes stream carries: they reload that Content, My Requests, the count of the Unseen ones and Home's For You rather than ask again and again. My Requests shows how many of a TV Show's aired episodes are ready, and asks the User to tell the Instance Administrator when a download is stuck. The mobile app works the same way, but keeps My Requests loaded in a tab: it asks for them and the count again each time the User opens it.

```mermaid
sequenceDiagram
  actor User
  participant Web as Web app
  participant Server
  participant Database
  participant Apps as Radarr, Sonarr, Sportarr or Chaptarr
  participant Filesystem

  loop every 30 seconds, a job
    Server->>Database: lists the Source Requests that aren't Downloaded or Deleted, of incomplete Content Requests, by Source
    loop each Source that has some, one after the other
      Server->>Apps: lists the files of their Content, or a TV Show's episodes, then its downloads when some have no file, and asks Radarr, Sonarr and Chaptarr to refresh them while downloading
      opt the app says it no longer has some Content
        Server->>Apps: reads GET /system/status, then that Content again
      end
      Server->>Database: saves the Download States that changed
      opt the app has files of their Content
        Server->>Filesystem: reads the new and changed videos with ffprobe, then their Keyframes from their index
        Server->>Database: saves them as Media Files, as a Media Import does
      end
    end
    Server->>Database: completes the Content Requests that a Source downloaded, whose Content has Media Files, which become Unseen again
    Server-)Web: a change for each Content whose status moved on, over the changes stream
  end
  Web->>Server: GET /api/me/requests/unseen-count, when WatchClub opens and on each change
  Server->>Database: counts the User's Unseen Content Requests
  Server-->>Web: the count, beside the link to My Requests
  User->>Web: opens My Requests
  Web->>Server: GET /api/me/requests
  Server->>Database: reads the Content Requests the User follows, with their Content, Source Requests and a TV Show's aired episodes
  Server->>Database: reads who recommended the ready ones' Content to the User
  Server-->>Web: those ready, and those on the way with their Content Request Status and a TV Show's ready episodes, the Unseen first
  opt the User stops getting notified about one
    Web->>Server: DELETE /api/me/requests/{content_id}
    Server->>Database: removes the User from its Request Subscribers
  end
  User->>Web: leaves My Requests
  opt some were Unseen
    Web->>Server: POST /api/me/requests/seen
    Server->>Database: saves when the User saw them
  end
```
