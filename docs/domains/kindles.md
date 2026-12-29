# Kindles

Kindles lets Users send the Library's Books to the Kindles they connect. The [glossary](../glossary.md#kindles) has its terms and rules.

## Send a Book

Read asks for the Book's files, as [Download](library.md#download-a-file) does, with the reason a Kindle doesn't take each one, if any. A Kindle only receives files by email, so the server attaches the file to one, and hands it to the [Mail Server](mail-server.md).

It sends during the request, not in a job: the User sees at once whether the Book left. The request can take minutes with a large Book, and stops when the User leaves. The server holds no database connection meanwhile. Amazon never tells whether the Book arrived, so the app gives the Sender Address to check instead.

```mermaid
sequenceDiagram
  actor User
  participant App as Web or mobile app
  participant Server
  participant Database
  participant Filesystem
  participant Mail as Mail server
  participant Amazon

  User->>App: presses Read
  App->>Server: GET /api/media/{media_id}/downloads
  App->>Server: GET /api/me/kindles
  Server-->>App: the files, the User's Kindles and the Sender Address
  User->>App: presses Send to Kindle, and picks one of several
  opt no Kindle yet
    User->>Amazon: approves the Sender Address, and copies their Kindle's
    User->>App: enters it, and presses Connect and send
    App->>Server: POST /api/me/kindles
  end
  App->>Server: POST /api/me/kindles/{id}/books
  Server->>Database: finds the Kindle, the Mail Server and the file's path
  Server->>Filesystem: checks the file's size, and reads it
  Server->>Mail: sends it, attached to an email
  Mail-->>Server: accepts it
  Server-->>App: sent
  Mail->>Amazon: delivers it, or not
```
