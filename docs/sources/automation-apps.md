# Automation Apps

Automation Apps, often called \*arr apps, download and organize one kind of Content each: Radarr for Movies, Sonarr for TV Shows, Sportarr for Sports Events and Chaptarr for Books. WatchClub imports the files they download, and has them download the Content that Users request. The app says what each file holds, so the files' names don't matter.

## Set up

Add a Source with the app's address and API key. WatchClub checks them, and checks that the app is recent enough: Radarr 5.3, Sonarr 4.0.10, Sportarr 4.1.12, Chaptarr 0.9.1000 or later. Chaptarr is beta and its API can change, so WatchClub only accepts the versions it was tested with. Then choose:

- **A quality profile and a root folder.** The Source holds the app's Content in that root folder and quality profile, and requested Content downloads there. To import a second root folder, such as one for 4K Movies, add a second Source.
- **A metadata profile**, for Chaptarr: which of an author's Books Chaptarr keeps when it adds the author for a request.
- **Where WatchClub sees the root folder**, when its path differs from the app's, such as when one of them runs in Docker.

## Imports

Each import asks the app for its files, with what it knows of them:

- **Radarr** gives each Movie's TMDB and IMDb IDs, title and year.
- **Sonarr** gives each TV Show's TMDB, TVDB and IMDb IDs, and each episode's season, number, title and air date.
- **Sportarr** gives each Sports Event's sportarr.net ID, and the Part each file holds, such as the Main Card. WatchClub leaves out the files that Sportarr hides from media servers, such as a UFC event's Parts once Sportarr has the whole event.
- **Chaptarr** gives each Book's title, author and Hardcover ID. WatchClub calls the Readarr-compatible API Chaptarr serves for ebooks, at `/ebook/api/v1`, so it only imports ebooks: EPUB, MOBI, AZW, AZW3 and PDF files. It leaves out the files Chaptarr didn't match to a Book.

Radarr, Sonarr and Sportarr download whatever format they find, so WatchClub imports their `.mkv`, `.mp4` and `.avi` files, and leaves out their other videos.

WatchClub then finds the Content at its Metadata Provider, as [Matching](matching.md) describes.

## Requests

A User requests a Movie, a TV Show, a Sports Event or a Book from its page, when it isn't in the Library and WatchClub has a Source of the app that downloads it: without Chaptarr, for instance, Request is disabled on Books. By default, Users can only request Open Content, which has no Sports Events yet, unless the host sets `ALLOW_REQUEST_ALL_CONTENT` to `true`. Every Radarr Source adds the Movie, every Sonarr Source the TV Show, every Sportarr Source the Sports Event, and every Chaptarr Source the Book's ebook, and searches for it, in its quality profile and root folder. The Users who want it follow it in My Requests, which shows whether the app is searching for it, downloading it or failed, until it's ready.

Every 30 seconds, WatchClub asks the apps how the downloads are going. Once one has downloaded a Movie, a Book, an episode or a Part of a Sports Event, WatchClub imports it then, without waiting for the next import.

A request is ready once the app has every file it monitors for the Content, and the Content is in the Library. Content that comes in another way, such as from a folder, doesn't complete the request, and a video downloaded in a format WatchClub doesn't import never joins the Library, so its request stays open.

Sonarr has its own rules:

- **WatchClub asks for the whole TV Show**: every season but the specials, and the seasons to come. A TV Show Sonarr already has keeps its own settings and the episodes it monitors, as Radarr keeps a Movie it has.
- **A TV Show is ready once Sonarr has every aired episode it monitors.** Until then, My Requests shows how many aired episodes are in the Library, with a bar of the share of Sonarr's episodes it has or downloads, and each episode can be watched once it's imported. Episodes that air later come in with the imports.
- **Sonarr decides which episodes there are.** It numbers them like TVDB, which splits some episodes differently from TMDB, so a request waits for Sonarr's episodes rather than TMDB's.
- **A TV Show Sonarr can't complete stays on the way**, such as when no release has some of its episodes. Its page still lets Users watch the episodes WatchClub has.

Sportarr has its own rules:

- **Only the requested Sports Event downloads.** Sportarr keeps each event in a league. WatchClub adds the league when Sportarr doesn't have it, in the Source's quality profile and root folder, without monitoring its other events.
- **A league Sportarr already has keeps its root folder.** When no Source has that folder, the event downloads but never comes in, and its request stays on "Almost ready".
- **The event downloads in the Source's quality profile**, whatever its league's. An event Sportarr already monitors or has keeps its own settings, as a Movie does in Radarr.
- **A UFC event downloads by Part**, unless Sportarr is set not to split events. Each Part can be watched once it's imported, and the event is ready once Sportarr has every Part it monitors but the Post Show, which it never waits for. An event whose Early Prelims never turn up stays on the way, although its Main Card can be watched.
- **WatchClub searches for an event that has started.** Sportarr finds one to come by itself, from its indexers' feeds.

Chaptarr has its own rules:

- **WatchClub finds the Book in Chaptarr by its Hardcover ID**, and adds the Book's ebook when Chaptarr doesn't have it, even beside an audiobook of it. Chaptarr lists every Book of its authors, so it has Chaptarr monitor and search for a listed Book without a file.
- **A new author gets the Source's settings**: its quality profile, root folder and metadata profile. An author Chaptarr already has keeps its own, as Radarr keeps a Movie it has: the Book then comes in only through the Source of its root folder, if there's one.
- **A new author can take Chaptarr hours to prepare.** WatchClub asks again for about a day, then follows the download. Meanwhile, the request shows "Not found, still looking", which is true, rather than "Download stuck", which would ask the Instance Administrator to act. An author that takes longer leaves the request on the way, although the next import brings the Book in.
- **Its files come in as the Book requested.** Chaptarr merges Hardcover's duplicate entries of a Book, and can name it by another of their IDs than the one WatchClub asked for. WatchClub keeps Chaptarr's own ID of the Book with the request, so its files hold the Book requested, whichever import brings them in.

## Not supported yet

- Requesting a whole league or season, choosing which Parts of a Sports Event to request, or requesting the missing Parts of one in the Library
- Choosing which seasons of a TV Show to request, or requesting the missing seasons of a TV Show in the Library
- Chaptarr's audiobooks
- Readarr, which Chaptarr forks, and Bookshelf: Readarr is archived, so their libraries come in through Filesystem Sources
