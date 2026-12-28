# Streaming

WatchClub streams videos to browsers, phones and TVs in HLS, the format they all play. It makes each stream from the file while someone watches, and keeps only a short cache.

## How it streams

Players download a video ahead of what they show, in pieces of about 6 seconds that each start on a Keyframe. WatchClub makes the pieces with ffmpeg the first time a player asks for them, about 2 minutes at a time. Everyone watching the same file shares them, whatever their languages.

## What plays

- **The Original**: the file's own video, copied as it is, when it's H.264, HEVC or AV1. Copying costs the server little.
- **Lower qualities**: the video re-encoded in H.264, in 1080p, 720p and 480p below the Original for slow connections, and in the Original's size, up to 1080p, for devices that can't decode it. The names are those of the usual sizes that the pictures fit in: 720p of a wide film is 1280 pixels wide, and less than 720 high. WatchClub makes each one only while someone plays it.
- **Audio**: every Audio Track, in stereo.
- **Subtitles**: the text subtitles in the file and in the files next to it.

WatchClub tells players how fast a connection each quality needs. For the Original, it measures the video the file holds when it imports it; for a re-encoded quality, it's the rate WatchClub encodes at. Players pick the best quality their device and connection can play, and switch while they play.

The re-encoded qualities follow the Original: a light file gets light copies, a heavy one copies that stay within what a slow connection carries. A lower quality that would need as much of a connection as a higher quality is left out, since no player would gain anything by switching to it.

## Server load

Copying the Original and converting the audio cost little. Re-encoding uses the processor. A recent desktop processor re-encodes a 1080p video many times faster than it plays, but a NAS or a small single-board computer may fall behind on HEVC or 4K files. When someone jumps elsewhere in a video, WatchClub stops converting the part they left.

## Cache

WatchClub keeps the pieces it makes in a cache folder for 30 minutes. So the cache holds about 30 minutes of each video someone plays: around 2 GB for a 1080p film, and up to 13 GB for a 4K one.

`CACHE_DIR` sets the folder. By default, it's in the system's temporary folder. The Docker image keeps it in `/cache`: mount a volume there to give it room.

```sh
docker run --volume watch_club_cache:/cache …
```

You can empty the folder while the server is stopped: WatchClub makes what it needs again.

## Thumbnails

WatchClub makes the Thumbnails of the seek bars ahead, for every video in the Library, and keeps them for good. Expect 5 to 15 MB per film.

Making them reads each file once, one at a time and at the lowest priority: about 3.5 minutes for a 2-hour 4K film on a recent computer, longer on a NAS. So the first ones of a large Library can take days.

They go in the `thumbnails` folder of `DATA_DIR`, which the Docker image keeps in `/data`: mount a volume there, or WatchClub makes them all again each time you update it. You don't need to back up that folder.

## Intros, recaps and credits

WatchClub also finds where the intro, the recap and the credits of each Movie and Episode are, one video at a time and at the lowest priority. It takes turns with the Thumbnails.

For an Episode, it reads up to 16 minutes of the file, once: about 1 GB for a 1080p one. A large Library can take a day or more. A new Episode is then compared with its season without reading the other files again.

What it needs for that goes in the `fingerprints` folder of `DATA_DIR`, about 31 KB per Episode. You don't need to back up that folder either.

## Not supported yet

- Picture subtitles, such as PGS and VobSub, which come from Blu-rays and DVDs
- HDR colors in the lower qualities: an HDR Original plays right on HDR screens
- The original surround audio, such as Dolby Digital 5.1, for home cinemas
- Hardware encoding
- Choosing a quality in the mobile Player
