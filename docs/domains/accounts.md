# Accounts

Accounts handles the Users: how the Instance Administrator sets up the Instance, how new people join with an Invitation, and how Users sign in and keep their password, Profile Picture and User Preferences. The [glossary](../glossary.md#accounts) has its terms and rules.

## Set up WatchClub

The first visitor of a new Instance, which has no Instance Administrator yet, creates the Instance Administrator in Setup. The database holds only one Instance Administrator, so once Setup has run, a second one can't be created.

```mermaid
sequenceDiagram
  actor Administrator as Instance Administrator
  participant Web as Web app
  participant Server
  participant Database

  Administrator->>Web: opens WatchClub for the first time
  Web->>Server: GET /api/instance
  Server->>Database: looks for the Instance Administrator
  Server-->>Web: needs setup, so the web app opens Setup
  Administrator->>Web: chooses a Username and a password
  Web->>Server: POST /api/instance/administrator
  Server->>Database: saves the Instance Administrator, with their To Watch Playlist, and starts a session
  Server-->>Web: signs the Instance Administrator in, with a session cookie
```

## Redeem an Invitation

The Instance Administrator shares an Invitation's link, and a new person creates their User with it. Creating the User, with their To Watch Playlist, counting the use and starting the session happen at once, and lock the Invitation, so that people who redeem it together don't exceed its Max Uses.

```mermaid
sequenceDiagram
  actor Administrator as Instance Administrator
  actor Person as New person
  participant Web as Web app
  participant Server
  participant Database

  Administrator->>Web: creates an Invitation, and shares its link
  Web->>Server: POST /api/invitations
  Server->>Database: saves the Invitation
  Person->>Web: opens the link
  Web->>Server: GET /api/invitations/redeemable
  Server->>Database: finds the Invitation
  Person->>Web: chooses a Username and a password
  Web->>Server: POST /api/invitations/redeem
  Server->>Database: saves the User and their To Watch Playlist, counts one use of the Invitation, and starts a session
  Server-->>Web: signs the User in, with a session cookie
```

## Sign in

A User signs in with their Username and password: on the web app, which keeps them signed in with a session cookie, or on the mobile app, which keeps a session token and sends it with every request.

```mermaid
sequenceDiagram
  actor User
  participant Web as Web app
  participant Mobile as Mobile app
  participant Server
  participant Database

  alt on the web app
    User->>Web: enters their Username and password
    Web->>Server: POST /api/auth/login
  else on the mobile app
    User->>Mobile: enters the Instance's address, their Username and password
    Mobile->>Server: POST /api/auth/login/token
  end
  Server->>Database: finds the User, and starts a session when the password is theirs
  alt on the web app
    Server-->>Web: signs the User in, with a session cookie
  else on the mobile app
    Server-->>Mobile: signs the User in, with a session token
  end
```

## Connect the mobile app

A signed-in User opens Get the app in the web app, which creates an App Sign-In Link. On a computer, it shows the QR code of a page of the web app, which their phone opens; on a phone, it opens that page itself. The page leads to the app's download, then opens the app with the Instance's address and the link's token. The token comes after the `#` of the page's address, which browsers don't send to the server. Nothing signs in until the User has seen which Instance and which User it is.

```mermaid
sequenceDiagram
  actor User
  participant Web as Web app
  participant Mobile as Mobile app
  participant Server
  participant Database

  User->>Web: opens Get the app
  Web->>Server: POST /api/me/app-sign-in-link
  Server->>Database: saves the App Sign-In Link, in place of the User's last one
  Server-->>Web: the link's token
  User->>Web: opens the page on their phone, installs the app, and taps Open WatchClub
  Web->>Mobile: opens, with the Instance's address and the token
  Mobile->>Server: GET /api/instance
  Mobile->>Server: POST /api/app-sign-in/check
  Server->>Database: finds whose link it is, unless it expired
  Server-->>Mobile: the User's Username, or none when the link no longer works
  User->>Mobile: checks the address and the Username, and taps Sign in
  Mobile->>Server: POST /api/app-sign-in
  Server->>Database: deletes the link, and starts a session
  Server-->>Mobile: signs the User in, with a session token
```

## Change a password

A signed-in User changes their password in Settings, with their current one, and is signed out on their other devices.

```mermaid
sequenceDiagram
  actor User
  participant Web as Web app
  participant Server
  participant Database

  User->>Web: types their current password, and a new one twice, in Settings
  Web->>Server: PUT /api/me/password
  Server->>Database: checks the current password
  Server->>Database: saves the new password, signs the User out on their other devices, and cancels their Password Reset Link and App Sign-In Link
  Server-->>Web: changed, or the current password is wrong, or the new one breaks the rules
```

## Change a Profile Picture

A User picks a picture and crops it to a square, in Settings on the web app or in You on the mobile app. The server makes it a small JPEG in the data folder. Each picture has a new ID, so the apps can keep it for good: the ID comes with the User wherever they show.

```mermaid
sequenceDiagram
  actor User
  participant App as Web or mobile app
  participant Server
  participant Data as Data folder
  participant Database

  User->>App: picks a picture, and crops it
  App->>Server: PUT /api/me/profile-picture
  Server->>Data: writes the picture as a small JPEG, unless it can't read it
  Server->>Database: saves the picture's ID, in place of the last one
  Server->>Data: deletes the last picture
  Server-->>App: the User, with the picture's ID
  App->>Server: GET /api/profile-pictures/{profile_picture_id}
  Server->>Data: reads the picture
  Server-->>App: the picture, which the app keeps
```

## Reset a forgotten password

The Instance Administrator creates a Password Reset Link for a User who forgot their password, and shares it. The User opens it and chooses a new password, which signs them out everywhere. The web app then signs out whoever is still signed in on the device, as it may be someone else, such as the Instance Administrator.

```mermaid
sequenceDiagram
  actor Administrator as Instance Administrator
  actor User
  participant Web as Web app
  participant Server
  participant Database

  Administrator->>Web: creates a Password Reset Link for a User, and shares it
  Web->>Server: POST /api/users/{user_id}/password-reset-link
  Server->>Database: saves the Password Reset Link, in place of the User's last one
  Server-->>Web: the link
  User->>Web: opens the link
  Web->>Server: GET /api/password-reset
  Server->>Database: finds whose link it is, unless it expired
  Server-->>Web: the User's Username, or none when the link no longer works
  User->>Web: chooses a new password
  Web->>Server: POST /api/password-reset
  Server->>Database: deletes the link, changes the password, signs the User out everywhere, and cancels their App Sign-In Link
  Web->>Server: POST /api/auth/logout
  Server->>Database: ends the session of whoever is signed in on the device, if anyone
```
