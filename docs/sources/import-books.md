# Book imports

WatchClub imports ebooks from a folder on your server, and finds the Book of each one on Hardcover. It leaves a file Unmatched rather than show the wrong Book, so the names of your folders and files matter.

## Set up

Add a Filesystem Source with the Media Type Ebook, and point it to the folder that holds your authors' folders, such as Readarr's, Bookshelf's or Calibre's library.

WatchClub imports EPUB, MOBI, AZW, AZW3, FB2, DjVu and PDF files. It doesn't import audiobooks or comics yet.

## Folders

WatchClub reads a Book's author and title from the file's path, and never opens the file:

- **The author** is the name of the folder right under the Source's folder.
- **The title** is the file's name, without the author's name, a series number such as `01`, and anything in brackets.

```text
Books/                                              ← the Source's folder
├── Frank Herbert/
│   └── Dune/
│       └── Frank Herbert - Dune.epub               ← Readarr and Bookshelf: Dune, by Frank Herbert
├── Mary Shelley/
│   └── Frankenstein (12)/
│       └── Frankenstein - Mary Shelley.epub        ← Calibre: Frankenstein, by Mary Shelley
├── Brandon Sanderson/
│   └── Mistborn/
│       └── 01 - The Final Empire.epub              ← The Final Empire, by Brandon Sanderson
└── Herman Melville - Moby Dick.pdf                 ← a file right in the Source's folder needs its author in its name
```

## Matching

WatchClub searches Hardcover for the title and the author, and keeps the first Book that has:

- **The file's title**, or the title of one of its editions, such as a translation: `Le Hobbit` finds *The Hobbit, or There and Back Again*.
- **An author whose last name is in the path**: in a folder named `Charlotte Brontë`, `Emma` finds Brontë's *Emma*, not Jane Austen's.

Case, accents and punctuation don't matter. A file whose path gives no author, such as `Books/Dune.epub`, stays Unmatched.

An EPUB and a PDF of one Book are two copies of it.

## Imports

Books import like videos: when you run a Media Import, and every 15 minutes, of the new and changed files. A changed file keeps its Book, and a renamed one is a new file, which is matched again.

Hardcover allows 60 requests a minute and 5,000 a day, and each new ebook takes one or two. A first import of a large library therefore takes a few days: each import matches about 30 new ebooks a minute, and the next imports try the ones left.

The Sources page counts each Source's Unmatched files. To match one, move or rename it to follow the layout above: the next import matches it.

## Not supported yet

- Audiobooks and comics
- Bookshelf and Chaptarr Sources: Readarr, the app they come from, is archived
- Reading a file's own title, authors or ISBN
- Reading, downloading and requesting Books
