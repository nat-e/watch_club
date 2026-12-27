# Subtitles

The Player offers each User a short list of subtitles, named after their language, and starts with a sensible default. It doesn't list every track a file has.

## The list

The Player lists one subtitle track per language and region among the Track Languages and the Content's original language, in alphabetical order. It names each in the User's language, such as English or Canadian French.

For each language, the Player lists a regular track, else an SDH track, such as English (SDH), which also describes sounds for deaf and hard of hearing viewers. A User who turns on Prefer SDH in Settings gets the SDH track first instead. It leaves out picture subtitles, such as PGS and VobSub, and the tracks whose file doesn't say what language they're in.

## Forced subtitles

Forced subtitles only translate what the audio's language doesn't cover, such as signs or lines in another language. The list leaves them out: they show by themselves while subtitles are off, in the language of the audio, when the file has them. Changing the audio changes them too. A language with only a forced track isn't in the list.

## The default

The file that the User plays starts with:

1. The subtitles in the User's Preferred Subtitle Language, unless the audio is in one of their Languages Without Subtitles.
2. Otherwise, subtitles off, with the forced ones of the audio's language.

When a language has several regions, such as French and Canadian French, the Player starts with the one of the User's country, else the one without a region.

A User who wants French subtitles, but none for French audio, watches an English film with French subtitles, and a French film with French forced subtitles when it has them. The User can pick other subtitles, or turn them off, and [the next Part or Episode](player.md#audio) keeps their choice. When subtitles are off, it shows its own forced ones.

## Import

WatchClub reads the subtitle tracks in each video, and the Subtitle Files next to it, whose names start with the video's, such as the ones Bazarr downloads: `Night of the Living Dead (1968).fr.srt`. It stores every track, and picks the ones to list when a User plays, so changing languages never needs a new import.

Files often mark their tracks wrongly, so WatchClub also reads each track's title and each file's name:

- **The language and region** come from the file, else from the title or name, such as `fr`, `pt-BR` or VFQ.
- **An SDH track** is one the file flags, or whose title or name says SDH, CC or HI.
- **A forced track** is one whose title says Forced or Signs, and a full track one whose title or name says Full or Complet. Otherwise, a track that its file or its name marks forced is forced only when it has fewer than 5 lines per minute of video. When the file doesn't count its lines, such a track is forced only when an Audio Track is in its language.

Within 15 minutes, the next import reads a new or changed Subtitle File without reading the video again.

## Not supported yet

- Picture subtitles, such as PGS and VobSub
- Subtitle styles: subtitles show as plain text
- Showing the current line after every seek: subtitles load in 2-minute parts, so a line that began in the part before may not show
- Downloading missing subtitles
