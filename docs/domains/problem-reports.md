# Problem Reports

Problem Reports lets Users tell the Instance Administrator what's wrong with a video, from the Player or the Remote. The [glossary](../glossary.md#problem-reports) has its terms and rules.

## Report a Problem

The app sends what its Screen shows: the time in the video, and the names of the audio, the subtitles and the Quality. It keeps them as they were when the form opened, even if the Screen moves on while the User writes. The server saves the names rather than the tracks' IDs, as reading a file again replaces its tracks. The mobile app works the same way.

```mermaid
sequenceDiagram
  actor User
  participant App as Player or Remote
  participant Server
  participant Database

  User->>App: presses Report a problem
  App->>App: pauses, in the Player only, and keeps what it shows
  User->>App: picks what's wrong, and adds details
  App->>Server: POST /api/problem-reports
  Server->>Database: saves the Problem Report, if the Media File is still there
  App->>User: closes the form, and thanks them
```

## Read and archive

The reports are only in the web app, with the other administration pages. Their titles come from what the Media File holds now, so matching it by hand corrects them. There are no live updates: the page loads when it opens, and when the app comes back to the foreground.

```mermaid
sequenceDiagram
  actor Admin as Instance Administrator
  participant Web as Web app
  participant Server
  participant Database

  Admin->>Web: opens Problem reports
  Web->>Server: GET /api/problem-reports
  Server->>Database: reads the open Problem Reports, then the titles of their Media Files
  Admin->>Web: plays the video at the time of the report
  Web->>Web: opens the Player, which starts there rather than where they stopped
  Admin->>Web: archives the report
  Web->>Server: PUT /api/problem-reports/{id}/archived
  Server->>Database: saves when, once
```
