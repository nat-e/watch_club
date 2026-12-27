# Folders

A Filesystem Source imports the files in a folder on your server. WatchClub never asks you what a file holds: it reads that from the file's path, so the names of your folders and files matter. Automation and library management apps already name them as WatchClub expects.
This being said, if your library comes from an Automation App like Radarr or Sonarr, we strongly encourage you to create a source of this type, which allows user to request content from Watch Club, and avoids matching errors.

## Set up

Add a Filesystem Source with its Media Type, and point it to the folder that holds that type of file. A Source has one Media Type, so keep Movies, TV Shows, Sports Events and Ebooks in separate folders.

WatchClub imports `.mkv`, `.mp4` and `.avi` videos, and EPUB, MOBI, AZW, AZW3 and PDF ebooks. It skips video samples and extras: files whose names end in a word such as `sample` or `trailer`, and folders such as `Extras`, `Featurettes` and `Samples`.

## Movies

A Movie's title and year come from its file's name, or the year from its folder's. An ID anywhere in the path finds it directly: `{tmdb-10331}`, `[imdbid-tt0063350]` or `tt0063350`.

```text
Movies/                                         ← the Source's folder
├── Night of the Living Dead (1968) {tmdb-10331}/
│   ├── Night of the Living Dead (1968).mkv     ← Night of the Living Dead, by its TMDB ID
│   └── Night of the Living Dead (1968).fr.srt  ← its French subtitles
└── The Kid (1921).mp4                          ← The Kid, by its title and year
```

## TV Shows

The folder that holds the season folders names the TV Show, with its title, year and IDs. Each file's name gives its season and episode numbers, such as `S01E26`, or a range, such as `S01E22-E23`.

```text
TV Shows/
└── Bonanza (1959) {tvdb-73378}/
    └── Season 01/
        ├── Bonanza - S01E22-E23.mkv            ← Episodes 22 and 23 of season 1
        └── Bonanza - S01E26 - The Avenger.mkv  ← Episode 26
```

A file right in the Source's folder names its TV Show before its numbers, such as `Bonanza - S01E26.mkv`. A file whose name gives no season and episode, such as one named after its air date, stays Unmatched.

## Sports Events

WatchClub reads Sportarr's names: the Sports Event's sportarr.net ID, and the Part the file holds, such as `pt2`. Without an ID, it finds the event by the title and year in the name.

```text
Sports/
└── WRC/
    └── Season 2024/
        ├── WRC - S2024E04 - pt1 - WRC Croatia Rally - Friday - sportarr-ev-369605.mkv
        └── WRC - S2024E04 - pt2 - WRC Croatia Rally - Saturday - sportarr-ev-369605.mkv
```

## Ebooks

A Book's author is the name of the folder right under the Source's folder. Its title is the file's name, without the author's name, a series number such as `01`, and anything in brackets. Point the Source to the folder that holds your authors' folders, such as Readarr's or Calibre's library.

```text
Books/                                              ← the Source's folder
├── Jane Austen/
│   └── Pride and Prejudice/
│       └── Jane Austen - Pride and Prejudice.epub  ← Readarr: Pride and Prejudice, by Jane Austen
├── Mary Shelley/
│   └── Frankenstein (12)/
│       └── Frankenstein - Mary Shelley.epub        ← Calibre: Frankenstein, by Mary Shelley
├── Arthur Conan Doyle/
│   └── Sherlock Holmes/
│       └── 01 - A Study in Scarlet.epub            ← A Study in Scarlet, by Arthur Conan Doyle
└── Herman Melville - Moby Dick.pdf                 ← a file right in the Source's folder needs its author in its name
```

An EPUB and a PDF of one Book are two copies of it: Download asks the User which one.
