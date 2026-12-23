# Playlists

Playlists lets Users keep Content in Playlists, starting with To Watch, and share them with other Users, who can view them, or edit them too. A Playlist's owner is a column of its row, and each User it's shared with has a Playlist Access. The [glossary](../glossary.md#playlists) has its terms and rules.

## Share a Playlist

Share replaces the Playlist's whole set of Playlist Access at once. A new Playlist Access is Shared Unseen until its User leaves their Playlists, and the link to Playlists counts them, reloading every minute: there are no live updates. The mobile app works the same way.

```mermaid
sequenceDiagram
  actor Owner
  actor Friend
  participant Web as Web app
  participant Server
  participant Database

  Owner->>Web: opens Share on a Playlist
  Web->>Server: GET /api/playlists/{id}/access
  Server->>Database: reads every other User, with their Playlist Access
  Owner->>Web: gives Friend View, saves
  Web->>Server: PUT /api/playlists/{id}/access
  Server->>Database: deletes the Playlist Access of the Users left out, inserts the new ones as Shared Unseen, and changes the others, at once
  Friend->>Web: opens Playlists
  Web->>Server: GET /api/playlists
  Server-->>Web: the Playlist under Shared with you, New
  Friend->>Web: leaves Playlists
  Web->>Server: PUT /api/playlists/seen
  Server->>Database: clears the Friend's Shared Unseen flags
```

## Add Content from a Playlist

In a Playlist, Add searches as the search page does, and asks which results the Playlist holds. Adding a result first loads it as its page does, which saves it the first time anyone opens it, then adds it by its ID. On a Content's page, Add to playlist adds it the same way, to any Playlist the User owns or can Edit, and checks those that hold it. The mobile app works the same way.

```mermaid
sequenceDiagram
  actor User
  participant Web as Web app
  participant Server
  participant Database
  participant Provider as Metadata Provider

  User->>Web: searches in Add, in a Playlist
  Web->>Server: GET /api/search
  Web->>Server: GET /api/playlists/{id}/held?ids=movie:9000003&…
  Server-->>Web: the results the Playlist holds, with their IDs
  User->>Web: adds a result
  Web->>Server: GET /api/contents/{content_type}/{external_id}
  alt the first time anyone opens it
    Server->>Provider: fetches the Content
    Server->>Database: saves it
  end
  Server-->>Web: the Content, with its ID
  Web->>Server: PUT /api/playlists/{id}/items/{content_id}
  Server->>Database: inserts the item, unless the Playlist holds the Content already
  Web->>Server: GET /api/playlists/{id}/items, and the User's Playlists
```

A Playlist's Contents load 40 at a time, the last added first. Playlist Items have UUIDv7 IDs, so each page starts after the last item of the page before, even once that item is removed.
