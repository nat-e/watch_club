# Matching

An import finds the Content of each new file at the Metadata Provider of its type: TMDB for Movies and TV Shows, sportarr.net for Sports Events and Hardcover for Books. It uses what the file's app or path says of its Content, and tries the surest first. WatchClub leaves a file Unmatched rather than show the wrong Content.

A file of a Movie or Book that a User requested holds the Content requested, whatever ID its app gives it: WatchClub knows which of the app's Content it asked for.

## Movies

WatchClub looks up the Movie at TMDB by its TMDB ID, else its IMDb ID, else its title and year. Radarr gives them all; a file's path gives its title and year, and sometimes an ID.

## TV Shows

WatchClub looks up the TV Show at TMDB by its TMDB ID, else its TVDB ID, else its IMDb ID, else its title and year. It then finds each episode the file holds among the TV Show's Episodes.

Sonarr and most file names number episodes like TVDB, which splits some episodes that TMDB keeps whole, so TVDB's and TMDB's numbers can drift apart. WatchClub therefore takes the Episode with the file's season and number when their titles match, else the one with the file's title that aired within a day of the file's air date, else the one with its number. When the file's title ends with a part number, such as `(2)`, and the Episode's doesn't, the file holds that Part of the Episode.

A file that holds a special, or whose name gives no season and episode, stays Unmatched.

## Sports Events

WatchClub looks up the Sports Event at sportarr.net by its sportarr.net ID, else its title and year: the only event of that year whose title shares the most of the file's first words, two at least. The file holds the Part that Sportarr or its name gives, such as `pt3`, else the first. Sportarr names the Parts, such as Prelims and Main Card.

## Books

Chaptarr gives each Book a Hardcover ID, which WatchClub looks up first: Chaptarr already found the Book, so its ID saves a search. It can name a duplicate entry of the Book on Hardcover, which then shows apart from the Book's other files. When Chaptarr gives no ID, or Hardcover no longer has that Book, WatchClub searches as for a folder's ebook, with Chaptarr's title and author.

WatchClub searches Hardcover for the title and the author, and keeps the first Book that has:

- **The file's title**, or the title of one of its editions, such as a translation: `Orgueil et Préjugés` finds *Pride and Prejudice*.
- **An author whose last name is in the path**: in a folder named `Charlotte Brontë`, `Emma` finds Brontë's *Emma*, not Jane Austen's.

Case, accents and punctuation don't matter. A file whose path gives no author, such as `Books/Frankenstein.epub`, stays Unmatched.

Hardcover allows 60 requests a minute and 5,000 a day, and each new ebook takes one or two. A first import of a large library therefore takes a few days: each import matches about 30 new ebooks a minute, and the next imports try the ones left.

## Updates

When a file matches a Content saved more than 15 minutes ago, WatchClub saves the Content again from its Metadata Provider, so that new Episodes and changed titles show.
