# Mail Server

Mail Server sends WatchClub's emails through the host's own mail server, which the Instance Administrator sets up. The [glossary](../glossary.md#mail-server) has its terms and rules.

It's the only domain that knows SMTP, and knows nothing of what it sends. [Kindles](kindles.md) is the only one that uses it.

## Set up the Mail Server

The server connects and signs in before it saves the settings, so wrong ones never replace those that work. It sends no email, so it can't tell whether the mail server accepts the Sender Address. The password is encrypted with `ENCRYPTION_KEY`, and never leaves the server: the form keeps the saved one unless the Instance Administrator enters another. They have to enter it again when the key changes: until then, nothing is sent.

A mail server's reply can quote email addresses, so the logs only have the kind of failure and the reply's code.

```mermaid
sequenceDiagram
  actor Admin as Instance Administrator
  participant Web as Web app
  participant Server
  participant Database
  participant Mail as Mail server

  Admin->>Web: opens Instance settings
  Web->>Server: GET /api/instance/mail-server
  Server-->>Web: the settings, without the password
  Admin->>Web: changes them, and saves
  Web->>Server: PUT /api/instance/mail-server
  opt no new password
    Server->>Database: reads the saved one
  end
  Server->>Mail: connects and signs in
  alt refused, or no answer within 15 seconds
    Server-->>Web: whether the connection or the sign-in failed
  else signed in
    Server->>Database: saves the settings, with the password encrypted
  end
```
