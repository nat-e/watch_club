# Videos

When WatchClub imports a video, it reads from the file what the Player needs: its tracks, the Subtitle Files next to it and its Keyframes.

## Files

WatchClub imports MKV, MP4 and AVI files, and leaves out other videos. WatchClub skips a video that ffprobe can't read, or that has no video stream, and the next import tries it again.

## Tracks

ffprobe reads each video's duration, bit rate and tracks:

- **Video Tracks**: the codec, size, frame rate and HDR format of each. The Player plays the Default Video Track: the one the file marks default, else the first. Cover art isn't a Video Track.
- **Audio Tracks**: the codec, channels and language of each, and whether it's a commentary or an audio description.
- **Text Tracks**: the subtitles in the file and in the Subtitle Files next to it, such as `Night of the Living Dead (1968).fr.srt`.

Files often mark their tracks wrongly, so WatchClub also reads the tracks' titles: an Audio Track titled VFQ is in French from Canada, and one titled Commentary is a commentary. [Subtitles](../playback/subtitles.md) describes how it reads Text Tracks.

## Keyframes

The Player streams a video in pieces of about 6 seconds. Without re-encoding a video, WatchClub can cut it only on a Keyframe: a frame that shows on its own, without the frames before it. WatchClub reads the Keyframes from the file's index, which MKV, MP4 and AVI files keep, in a moment. It also notes how many bytes of video lie between Keyframes, which tells players how fast a connection the video needs.

The rare video without an index or a duration, such as a recording that was cut short, must be read from start to end, which can take minutes. An import does it last, and only once the file hasn't changed for 5 minutes. When it fails, WatchClub waits a day to try again, unless the file changes.

## Download

Any User can download a Movie, a Sports Event or a TV Show Episode in the Library, from its page, on the web and on phones and tablets. They get the video as it is on the server, under its own name, without the Subtitle Files next to it. When the Library has several files of it, such as one in 4K and one in 1080p, or a UFC event's Prelims and Main Card, Download asks which one.

A phone downloads in its browser, so the download goes on outside the app. An interrupted download can resume, until the User signs out.

## Changes

WatchClub reads a video again when its size or modification time changes, and when the Instance Administrator imports all of a Source's files. It reads a new or changed Subtitle File without reading its video.

## Not supported yet

- Other formats, such as MOV, WebM and MPEG-TS
- Seek-bar thumbnails
