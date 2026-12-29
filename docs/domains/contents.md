# Contents

Contents finds the Movies, TV Shows, Sports Events and Books that Users search for and open, at their Metadata Provider, and saves them with their Media. The [glossary](../glossary.md#contents) has its terms and rules.

## Search for Content

A User searches for Movies, TV Shows, Sports Events or Books, one Content Type at a time, which the server looks for at its Metadata Provider. TMDB lists videos among the Movies, which the server leaves out: when a page of Movies only has videos, it reads the next one.

A User can also keep only what's in the Library, which the server then finds in the database: each word they type must start a word of one same title, the original one or the one in any Locale. The shortest title comes first.

```mermaid
sequenceDiagram
  actor User
  participant Web as Web app
  participant Server
  participant Database
  participant Providers as Metadata Providers

  User->>Web: picks Movies, TV Shows, Sports Events or Books, and types what they look for
  Web->>Server: GET /api/search
  alt only what's in the Library
    Server->>Database: finds the Library's Content of the type by title, in the User's Locale
  else
    Server->>Providers: searches the Metadata Provider of the type
  end
  Server-->>Web: a page of results, and the next page's number, which the web app asks for when the User scrolls to the end
```

## Open a Content page

A User opens the page of a Movie, a TV Show, a Sports Event or a Book. The first time anyone opens it, the server saves it from its Metadata Provider; when it was saved over a day ago, the page shows it at once, and a job saves it again later: one job, however many Users open the page before it ends.

```mermaid
sequenceDiagram
  actor User
  participant Web as Web app
  participant Server
  participant Database
  participant Providers as Metadata Providers

  User->>Web: opens the page of a Movie, a TV Show, a Sports Event or a Book
  Web->>Server: GET /api/contents/{content_type}/{external_id}
  Server->>Database: finds the saved Content, in the User's Locale
  alt saved over a day ago
    Server->>Database: queues a job that saves it again, unless the same one waits or runs
  else not saved
    Server->>Providers: fetches it
    Server->>Database: saves it, with its Media, and reads it back in the User's Locale
  end
  Server-->>Web: the Content, or not found when its Metadata Provider doesn't know it
  User->>Web: opens a TV Show's Episodes
  Web->>Server: GET /api/contents/{content_id}/media
  Server->>Database: reads its Media in watching order, specials last, in the User's Locale, with whether each one is in the Library
  opt later, when a job was queued
    Server->>Providers: fetches the Content again
    Server->>Database: saves what changed
  end
```
