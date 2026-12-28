# The Player

Users watch Movies, TV Show Episodes and Sports Events in the Player, on the web and in the mobile app, on phones and TVs. Any User can play anything in the Library.

## Play

- **A Movie or a Sports Event** plays from its page.
- **A TV Show** plays from its page the Episode the User watches next, which Play names, such as Play S01E04: the one they stopped in the middle of, else the one after the last they watched, with specials after the seasons, else the first one they haven't watched, or the first one of all. While that Episode isn't in the Library, Play is disabled and says so. Each Episode in the Library also plays from the list of Episodes on the TV Show's page.

A Movie, a TV Show or a Sports Event also plays from its poster in Browse, on Home and in My Requests, and from a recommendation in the Inbox, which open the same Media as its page. The poster shows Play once the User points at it, or on a first tap on a touch screen: the next tap plays, or opens the page beside the button.

When the Library has several versions of what plays, such as one in 4K and one in 1080p, Play asks which one, with the definition, the size, the audio languages and the name of each file. The one the User last played of that Movie, TV Show or Sports Event is already selected, else the closest to it, else the best one.

Home shows the Contents the User is in the middle of, the last watched first, and plays each from where they stopped, or the Episode that comes next. Hiding one takes it off Home until they play it again.

## Resume

The Player saves where the User is as they watch, and Play then shows as Resume: it starts there, on any of their devices. A Media is watched once they played 90% of it, or reached its credits, and then plays from its beginning. Watching it again keeps it watched, and saves where they stop.

A bar shows how far they got on Home, on the Episodes and in Playlists.

A Content's page shows every User who watched it, or is at least 10% into it, and whether they finished it.

The position goes with the Media rather than its file, so it stays in another version, such as a better one that replaced the one they were watching.

## What the others see

Home shows every User who else is watching something now, and what: a Movie, a Sports Event, or an Episode with its number. They leave that list as they pause or stop. Below it, the Activity Feed says what each User finished lately, with an evening of Episodes on one line. Marking something as watched doesn't show there.

## One screen at a time

A User watches on one screen at a time: a browser, a phone or [a TV](casting.md). Meanwhile, their other devices show a bar with its name, such as Chrome on Mac or iPhone, and control it with [the Remote](casting.md#the-remote).

Playing something on another device, or in another tab, plays it on the screen that's already in use. **Watch here**, on the Remote, moves the video to the device in their hand instead, at the same second: the other screen stops, and says "Playing somewhere else".

A phone that's locked, or shows another app, leaves the bar, so playing on another device then plays there. When the User comes back to the phone, it's in the bar again, or says that they're watching somewhere else.

## What plays

The Player plays one file at a time. When it ends, the Player plays the next Part, such as a UFC event's Main Card after its Prelims, then the next Episode that the file didn't hold: after a file of Episodes 1 and 2 comes Episode 3. After the last, or when that Episode isn't in the Library, it closes. A file that follows, or that previous and next open, always starts at its beginning, even when the User had stopped in the middle of it.

On the web and on a phone, the Player first counts down 5 seconds, from the start of the credits, or 5 seconds before the end when WatchClub didn't find them. A button fills up meanwhile, and plays the next file at once. Cancel stays on this one, even once it ends, until the User moves on themselves.

What plays next is in the closest version to the file before it, without asking: the closest definition, then HDR or not, then the same Source, then the closest bit rate. So a TV Show stays in 1080p, or goes on in what the next Episode has.

## Controls

- **On the web**: Back, the titles, play, seek (with 10-second jumps and keyboard shortcuts), the quality, audio and subtitle menus (folded into a Settings menu on narrow screens), mute, fullscreen, and casting to a TV, and previous and next, which name and open the previous or next Part or Episode. Next is disabled when that Episode isn't in the Library.
- **On a phone**: the same, but the quality, mute and fullscreen, with the audio and the subtitles in one sheet, and AirPlay on an iPhone. A tap shows or hides them, and they hide after 4 seconds while the video plays. The Player turns with the phone, and the rest of the app stays in portrait. On a tablet, every screen turns.
- **On a TV's own app**: the system's controls, with its audio and subtitle menus.

A flag button, in the Settings menu on narrow screens of the web, reports a problem to the Instance Administrator: the User picks what's wrong, such as the audio or the picture quality, and adds details if they want. The report has the time in the video, and the audio, the subtitles and the quality that played. The video pauses meanwhile. The Instance Administrator reads the reports in Problem reports, in the web app, plays the video at that time, and archives those they handled.

Pointing at the seek bar, or dragging along it, shows a small picture of the scene there. The apps on TVs don't have them. WatchClub makes these Thumbnails ahead, one every 5 seconds: a new video gets them within minutes, once those before it are done. Until then, the seek bar only shows the time.

On the web and on a phone, a button skips the intro or the recap of a Movie or an Episode while it plays, whether the controls show or not. WatchClub finds them ahead, from the names of the file's chapters, else, for an intro, from the audio that the Episodes of a season share. So an Episode alone in its season only has the intro its chapters name.

## Audio

Each file starts with the Audio Track in the User's Preferred Audio Language, else in the Content's original language, else the file's default. The Player skips commentaries and audio descriptions unless the file has nothing else, and counts an Audio Track without a language as in the original language, unless another one is in it, other than a commentary or an audio description: its language is then unknown. The User can switch to any Audio Track.

The menu names each one after its language and region, in the User's language, with its title when it adds something, such as French (Canada, VFQ) or English (Commentary), and marks the original audio: English - Original. Bokmål and Nynorsk count as Norwegian.

The next Part or Episode goes on in the same audio language, and with subtitles in the same language or off, also when the User picks it on [the Remote](casting.md#the-remote). When it doesn't have that language, it starts with the User's preferences, as when they open the Player again.

Every Audio Track plays in stereo.

## Subtitles and quality

[Subtitles](subtitles.md) describes which subtitles the Player offers and starts with. The Player picks the video's quality itself, for its device and connection, as [Streaming](streaming.md) describes, and on the web the User can pick one from the quality menu.

## Errors

When an error stops the video, the Player reloads it once from where it stopped, or where it was to start, and shows the error if it stops again, with a button to report the problem.

## Not supported yet

- Choosing a quality in the mobile app
- Skipping intros and recaps, and counting down to the next Episode, on a TV
- Reporting a problem in a TV's own app
- Controlling a locked phone from another device
- Watch parties
