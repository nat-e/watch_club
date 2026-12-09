# Automation Apps

Automation Apps, often called \*arr apps, download and organize one kind of Content each: Radarr for Movies, Sonarr for TV Shows and Sportarr for Sports Events. WatchClub imports the files they download, and has Radarr download the Movies that Users request. The app says what each file holds, so the files' names don't matter.

## Set up

Add a Source with the app's address and API key. WatchClub checks them, and checks that the app is recent enough: Radarr 5.3, Sonarr 4.0.10, Sportarr 4.1.12 or later. Then choose:

- **A quality profile and a root folder.** The Source holds the app's Content in that root folder and quality profile, and requested Content downloads there. To import a second root folder, such as one for 4K Movies, add a second Source.
- **Where WatchClub sees the root folder**, when its path differs from the app's, such as when one of them runs in Docker.

## Imports

Each import asks the app for its files, with what it knows of them:

- **Radarr** gives each Movie's TMDB and IMDb IDs, title and year.
- **Sonarr** gives each TV Show's TMDB, TVDB and IMDb IDs, and each episode's season, number, title and air date.
- **Sportarr** gives each Sports Event's sportarr.net ID, and the Part each file holds, such as the Main Card. WatchClub leaves out the files that Sportarr hides from media servers, such as a UFC event's Parts once Sportarr has the whole event.

An app downloads whatever format it finds, so WatchClub imports its `.mkv`, `.mp4` and `.avi` files, and leaves out its other videos.

WatchClub then finds the Content at its Metadata Provider, as [Matching](matching.md) describes.

## Requests

A User requests a Movie from its page, when the Movie isn't in the Library. Every Radarr Source adds the Movie and searches for it, in its quality profile and root folder. The Users who want the Movie follow it in My Requests, which shows whether Radarr is searching for it, downloading it or failed, until the Movie is in the Library.

Every 30 seconds, WatchClub asks Radarr how the downloads are going. Once Radarr has downloaded a Movie, WatchClub imports it at once, without waiting for the next import. A Movie downloaded in another format never joins the Library, so its request stays open.

## Not supported yet

- Requesting TV Shows and Sports Events
- Readarr: the app is archived, so Ebooks come from Filesystem Sources
