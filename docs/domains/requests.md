# Requests

Requests lets Users ask for a Movie that isn't in the Library: the Radarr Sources download it, and the Users who want it follow it in My Requests until it's ready. The [glossary](../glossary.md#requests) has its terms and rules.

## Request a Movie

A User requests a Movie from its page, and becomes a Request Subscriber of its Content Request, which the first User to request it creates. A new Content Request queues a job that asks every Radarr Source to download the Movie, and tries again when one fails. The mobile app works the same way.

```mermaid
sequenceDiagram
  actor User
  participant Web as Web app
  participant Server
  participant Database
  participant Radarr

  User->>Web: opens the page of a Movie that isn't in the Library
  Web->>Server: GET /api/contents/{content_id}/availability
  Server->>Database: reads whether the Content has Media Files, and the Content Request the User follows
  Server-->>Web: Requestable, so the page shows Request
  User->>Web: requests the Movie
  Web->>Server: PUT /api/me/requests/{content_id}
  Server->>Database: creates the Content Request unless there's one, and makes the User a Request Subscriber
  Server->>Database: queues a job, for a new Content Request
  Server-->>Web: done, then the page shows the Content Request Status
  loop the job, for each Radarr Source without a Source Request for the Movie
    Server->>Radarr: adds the Movie and searches for it, unless Radarr has it
    Server->>Database: saves the Source Request
  end
```

## Follow a Content Request

Every 10 seconds, a job brings the Content Requests up to date: it completes those whose Movie has Media Files, from any Source, and saves what Radarr shows of the others' downloads. Once Radarr has downloaded a Movie, the next [Media Import](sources.md#run-a-media-import) of its Source brings the file in, and the job completes the Content Request. The link to My Requests counts the Unseen ones, and My Requests asks for them again every 10 seconds while one is Searching, Downloading or Importing. The mobile app works the same way.

```mermaid
sequenceDiagram
  actor User
  participant Web as Web app
  participant Server
  participant Database
  participant Radarr

  loop every 10 seconds, a job
    Server->>Database: completes the Content Requests whose Content has Media Files, which become Unseen again
    loop each Source Request that isn't Downloaded, of an incomplete Content Request
      Server->>Radarr: reads the Movie and its downloads, which it asks Radarr to refresh while downloading
      Server->>Database: saves its Download State, when Radarr shows one
    end
  end
  loop once WatchClub opens, then every minute
    Web->>Server: GET /api/me/requests/unseen-count
    Server->>Database: counts the User's Unseen Content Requests
    Server-->>Web: the count, beside the link to My Requests
  end
  User->>Web: opens My Requests
  Web->>Server: GET /api/me/requests
  Server->>Database: reads the Content Requests the User follows, with their Content and Source Requests
  Server-->>Web: those ready to watch, and those on the way with their Content Request Status, the Unseen first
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
