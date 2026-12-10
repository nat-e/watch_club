# Imports

WatchClub brings your videos and ebooks into the Library from Sources: folders on your server, and Automation Apps such as Radarr. A Media Import lists a Source's files, reads the new ones, finds the Content each one holds and saves them in the Library.

## Sources

The Instance Administrator adds Sources on the Sources page. Each has one Media Type: Movies, TV Show Episodes, Sports Events or Ebooks.

- **A folder on your server**: a Filesystem Source. WatchClub reads what each file holds from its path, as [Folders](folders.md) describes.
- **An Automation App**: the app lists the files it downloaded and says what each one holds. Radarr, Sonarr and Chaptarr also download the Movies, TV Shows and Books that Users request. See [Automation Apps](automation-apps.md).

Deleting a Source removes its files from WatchClub and leaves them on disk.

## What an import does

1. **Lists the Source's files**, without video samples and extras, such as trailers.
2. **Reads each new video**: its tracks, the Subtitle Files next to it and its Keyframes, as [Videos](../library/videos.md) describes. It doesn't read ebooks.
3. **Finds what each new file holds**: its Movie, TV Show Episodes, Sports Event or Book, at TMDB, sportarr.net or Hardcover, as [Matching](matching.md) describes.
4. **Saves the files** in the Library, and removes those gone from disk.

When a file's size or modification time changes, WatchClub reads it again, and the file keeps its Content. A renamed file is a new one, which WatchClub matches again.

## When imports run

- **Every 15 minutes**, of each Source's new and changed files.
- **When the Instance Administrator runs one**, of the new and changed files or of all of them, which reads every video again.
- **When Radarr, Sonarr or Chaptarr downloads a requested Movie, episode or Book**, of its files, at once.

A Source runs one import at a time. When a file fails, the import goes on with the others, and the next import tries it again. An import that can't list its Source's files stops and removes nothing.

## Unmatched files

WatchClub leaves a file Unmatched, out of the Library, rather than show the wrong Content. The Sources page counts each Source's Unmatched files, and the Media Browser lists them. To match one, rename or move it as [Folders](folders.md) describes, or fix it in its app: the next import matches the renamed file. Or match it by hand in the Media Browser: later imports keep it.
