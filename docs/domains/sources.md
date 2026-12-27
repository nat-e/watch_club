# Sources

Sources sets up where WatchClub imports Media Files from, a folder on the server or an Automation App, and runs their Media Imports, which the [Library](library.md) saves. It also has the Automation Apps download the Content that Users [request](requests.md). One client per Source, `ServarrApp`, runs every call to its Automation App. The [glossary](../glossary.md#sources) has its terms and rules.

## Add an Automation App Source

The Instance Administrator adds a Radarr Source: WatchClub checks the app's address and API key, and that it's a version WatchClub works with, then lists its quality profiles and root folders, which the Instance Administrator chooses the Source's from. Sonarr, Sportarr and Chaptarr Sources work the same way, and Chaptarr's also lists its ebook metadata profiles, of which the Instance Administrator chooses one for the authors it adds. Users can then [request](requests.md) the Content that the app downloads, until its last Source is deleted: adding an Automation App Source and deleting any Source publish a change, so that every open app reloads what its Contents offer.

```mermaid
sequenceDiagram
  actor Administrator as Instance Administrator
  participant Web as Web app
  participant Server
  participant Database
  participant Radarr

  Administrator->>Web: enters Radarr's address and API key
  Web->>Server: POST /api/sources/test-servarr-connection
  Server->>Radarr: checks it's Radarr, at a version WatchClub works with, and gets its quality profiles and root folders
  Server-->>Web: the quality profiles and root folders, or whether the address or the API key is wrong, or Radarr too old
  Administrator->>Web: chooses a quality profile and a root folder
  Web->>Server: POST /api/sources
  Server->>Database: saves the Source, with its API key encrypted
  Server-)Web: a change for what every Content offers, over the changes stream of every User
```

## Change a Source

The Instance Administrator changes the Source Configuration of an Automation App's Source: the web app tests the connection to the app, with the saved API key unless they enter a new one, then saves it. Radarr stands for the Automation Apps.

```mermaid
sequenceDiagram
  actor Administrator as Instance Administrator
  participant Web as Web app
  participant Server
  participant Database
  participant Radarr

  Administrator->>Web: changes the app's URL, and enters a new API key, or none to keep the saved one
  Web->>Server: POST /api/sources/{id}/test-servarr-connection
  Server->>Database: finds the Source and its saved API key
  Server->>Radarr: checks that it answers, takes the API key and is a version WatchClub works with, and lists its quality profiles and root folders
  Server-->>Web: the app's quality profiles and root folders, or whether its URL or API key is wrong, or the app too old
  Administrator->>Web: chooses a quality profile, a root folder, and where WatchClub sees that folder
  Web->>Server: PUT /api/sources/{id}
  Server->>Database: finds the Source, whose Source Type and Media Type the change must keep
  Server->>Database: saves the Source Configuration, and the new API key, encrypted, when there is one
  Server-->>Web: the changed Source, or the error to fix, such as a local root folder WatchClub can't read
```

## Run a Media Import

The Instance Administrator runs a Media Import for a Source, of its new and changed files or of all its files, and every 15 minutes WatchClub runs one of the new and changed files of each Source. A job lists the Source's files, and the Library brings them in, as [Import Media Files](library.md#import-media-files) shows. A file of the Content that one of the Source's Source Requests names holds that Content, as Chaptarr can name a requested Book by another Hardcover ID. The job then saves that the Media Import finished, even when it failed, so that a failed one doesn't leave the Source importing.

```mermaid
sequenceDiagram
  actor Administrator as Instance Administrator
  participant Web as Web app
  participant Server
  participant Database
  participant Apps as Automation App
  participant Filesystem

  Administrator->>Web: runs a Media Import for a Source, of its new and changed files or of all its files
  Web->>Server: POST /api/sources/{id}/media-imports
  Server->>Database: queues the Media Import, unless one for the Source waits or runs
  Server-->>Web: accepted, or a conflict when a Media Import for the Source waits or runs
  opt every 15 minutes
    loop each Source
      Server->>Database: queues a Media Import of its new and changed files, unless one waits or runs
    end
  end
  Server->>Server: a job runs the Media Import
  alt Radarr
    Server->>Apps: lists its Movies, with their files
  else Sonarr
    Server->>Apps: lists its series, then the episodes of each, with their files
  else Sportarr
    Server->>Apps: lists its Sports Events, with their files
  else Chaptarr
    Server->>Apps: lists its authors, the files of each author with ebooks, then their Books
  else Filesystem
    Server->>Filesystem: lists the videos or ebooks in its folder
  end
  opt an Automation App
    Server->>Database: reads the Content of the Source's Source Requests
  end
  Server->>Server: the Library imports the files
  Server->>Database: saves that the Media Import finished
  Administrator->>Web: opens the Sources page
  Web->>Server: GET /api/sources
  Server->>Database: reads the Sources, whether a Media Import for each waits or runs, and their numbers of files and Unmatched files
```
