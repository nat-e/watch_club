# Glossary

WatchClub is a self-hosted, private, invite-only media server where people can watch and discuss **Content**. Discovery is curated by other people's recommendations, and it invites **Users** to engage about the **Content**.

For each domain: its terms, which the code, the docs and the interface use, and its rules. Its page in [`domains`](domains) shows its main flows, and its tables are in the data model of the [architecture model](architecture), `data-model.c4`, which `pnpm c4` shows.

A change to a domain updates this file first, in the first commit of its pull request.

## Accounts

### Terms

**User**:
A person with a WatchClub account.

**Username**:
A **User**’s unique public name in WatchClub.

**Profile Picture**:
The picture a **User** chose to show in their avatar, in place of their initial.

**Instance**:
One installation of WatchClub, for a group of **Users**.

**Instance Name**:
The name **Users** see for the **Instance**, which the **Instance Administrator** chooses.

**Instance Administrator**:
The single **User** who administers the **Instance**.

**Invitation**:
A link the **Instance Administrator** shares so that new people can create their **User**.

**Max Uses**:
The most **Users** an **Invitation** can create. Unlimited when unset.

**Redeem Invitation**:
A new person creates their **User** through an **Invitation**, which counts one use against its **Max Uses**.

**Password Reset Link**:
A link the **Instance Administrator** shares so that a **User** who forgot their password can choose a new one.

**App Sign-In Link**:
A link that signs a **User** in to the mobile app without their password, which they create for themselves in the web app.

**Locale**:
A language and country preference.

**User Preferences**:
A **User**’s personal choices that shape their WatchClub experience.

**Track Language**:
A language a **User** can choose for audio and subtitles: English, French or Polish.

**Preferred Audio Language**:
The language a **User** wants to hear: the original language of the **Content**, or a **Track Language**.

**Preferred Subtitle Language**:
The **Track Language** a **User** wants subtitles in, or none.

**Languages Without Subtitles**:
The audio languages a **User** watches without subtitles.

**Prefer SDH**:
A **User**'s choice to get the **SDH Text Track** of each language that has one.

### Rules

- A **User** has exactly one **Username**
- A **User** has at most one **Profile Picture**, which only they add, change or remove, and which every **User** sees. Deleting a **User** deletes their **Profile Picture**
- **User Preferences** belong to one **User** and are managed only by that **User**
- **User Preferences** include the **User**’s preferred **Locale**
- **User Preferences** include the **User**’s **Preferred Audio Language**, **Preferred Subtitle Language**, **Languages Without Subtitles** and **Prefer SDH**
- A new **User** gets subtitles in the language of their **Locale**, except when the audio is already in it
- Every **User** can see every other **User**
- An **Invitation** is the only way a new person joins WatchClub
- Only the **Instance Administrator** creates, changes and deletes **Invitations**
- An **Invitation** can be redeemed for 7 days after its creation, until it reaches its **Max Uses**
- Only new people **Redeem Invitations**: a signed-in **User** never does
- Deleting an **Invitation** keeps the **Users** it created
- Only the **Instance Administrator** changes the **Instance Name**, which has up to 30 characters and is WatchClub until then
- The **Instance Administrator** can delete any other **User**, and can't be deleted
- Only the **Instance Administrator** creates **Password Reset Links**, for any **User**
- A **Password Reset Link** works once, for 3 days, and a new one replaces the **User**'s last one
- A **User** who changes their password is signed out on their other devices; one who resets it with a **Password Reset Link** is signed out everywhere, and signs in again
- Every **User** creates **App Sign-In Links**, only for themselves
- An **App Sign-In Link** works once, for 30 minutes. A new one replaces the **User**'s last one, and a new password cancels it

## Conversations

### Terms

**Recommend Content**:
A **User** sends one **Content** to one or more other **Users**, which starts a **Conversation** with them.

**Conversation**:
The **Messages** about one **Content** between the **User** who recommended it and the **Users** they recommended it to.

**Participant**:
A **User** in a **Conversation**.

**Message**:
Something a **Participant** posts in a **Conversation**: the recommendation that starts it, or text.

**Inbox**:
The WatchClub interface where a **User** sees their **Conversations**.

### Rules

- A **User** can **Recommend Content** to any other **Users**
- **Recommend Content** starts a new **Conversation** whose **Participants** are the recommending **User** and every **User** they recommended it to
- A **Conversation**'s **Participants** are set when it starts: nobody can join or leave it later
- A **Conversation** is about exactly one **Content**: a **Movie**, a **TV Show**, a **Sports Event** or a **Book**, never a **TV Show Episode**
- Recommending a **Content** again, even to the same **Users**, starts another **Conversation**
- A **Conversation** always starts with the recommendation itself as its first **Message**, which can include text
- A **Message** has up to 2,000 characters of text; only the recommendation can have none
- Each **Participant** has read a **Conversation** up to one **Message**; the **Messages** after it are unread for them
- Opening a **Conversation** reads it up to its last **Message**, and posting a **Message** reads it up to that **Message**
- Any **Participant** can post **Messages** in the **Conversation**
- Only **Participants** can see a **Conversation**
- A **Conversation** shows in the **Inbox** of each of its **Participants**, and on its **Content**'s page; the link to the **Inbox** counts the **Conversations** with unread **Messages**
- Deleting a **User** keeps their **Messages**, shown as a deleted **User**'s, and removes them from the **Participants**; their **Conversations** go on for the others

## Contents

### Terms

**Content**:
A creative work or an event, such as a **Movie**, a **TV Show**, a **Sports Event** or a **Book**.

**Movie**:
A **Content** whose **Content Type** is Movie.

**TV Show**:
A **Content** whose **Content Type** is TV Show.

**Sports Event**:
A **Content** whose **Content Type** is Sports Event, such as a UFC event or a Formula 1 race. Its metadata comes from sportarr.net, in English only.

**Book**:
A **Content** whose **Content Type** is Book.

**Ebook**:
A **Book**'s **Media**, which **Users** **Read** on a Kindle or in another app, and which ebook files, such as EPUBs or PDFs, bring.

**TV Show Episode**:
A numbered part of a **TV Show**, in one of its seasons.

**Content Type**:
The kind of **Content**: Movie, TV Show, Sports Event or Book.

**Open Content**:
A **Content** in the US public domain, or under a Creative Commons license. WatchClub keeps a list of them for each **Content Type** but **Sports Events**.

**Metadata Provider**:
A catalog where **Content** metadata comes from, such as TMDB, sportarr.net (for **Sports Events**) or Hardcover.

**External ID**:
The identifier of a **Content** within one **Metadata Provider**.

**Content Localization**:
A **Content**'s texts and poster in one **Locale**, such as its title and overview.

**Genre**:
A kind of story a **Movie** or **TV Show** tells, such as Drama or Comedy.

**Rating**:
How good people found a **Movie** or **TV Show**: the average of their votes out of 10 on its **Metadata Provider**.

**Media**:
What **Users** play or **Read** inside a **Content**: a **Movie**'s one Media, each **TV Show Episode**, a **Sports Event**, a **Book**'s **Ebook**.

**Media Type**:
The kind of **Media**: Movie, TV Show Episode, Sports Event or Ebook. It decides the **Content Type** that the **Media** belongs to.

### Rules

- A **Content** is found at the **Metadata Provider** of its **Content Type** by its **External ID**, which the **Metadata Provider** can change, such as when it deletes a duplicate; different **Content Types** may share the same **External ID**
- A **Content** has exactly one **Content Type**
- A **User** can search for any **Movie** or **TV Show** on TMDB, **Sports Event** on sportarr.net, or **Book** on Hardcover, in the **Library** or not, or keep only what's in the **Library**, found by its original title or its title in any **Locale**
- A **User** searches one **Content Type** at a time, starting on the one **Browse** shows when they open search from there, else on **Movies**
- Searching for **Movies** leaves out what TMDB flags as videos rather than movies, such as filmed sports events, concerts and compilations: **Sports Events** come from sportarr.net
- Opening a **Content** saves it from its **Metadata Provider**, with its **Media**, and its page then shows what's saved
- A **Content** has a **Content Localization** in every **Locale**: each text in the Locale's language when its **Metadata Provider** has it, else in English, else in its original language
- A **TV Show**'s **Media** are listed in watching order: its seasons, then its specials
- A **Book** has one **Media**, its **Ebook**

## Library

### Terms

**Library**:
All the **Content** that is available on the **Instance** and has **Media Files**.

**Media File**:
A file that brings **Media** to the **Instance**, such as a video or an ebook, which WatchClub imports from a **Source**. It holds one or more **Parts**, or none when it's **Unmatched**.

**Part**:
A piece of a **Media**, in watching order, that a **Media File** holds. Most **Media** have one, the whole of it, such as a **Movie**'s. A **Sports Event** can have several, such as a UFC event's Prelims and Main Card, which Sportarr names.

**Unmatched**:
A **Media File** whose **Media** WatchClub didn't find: it holds no **Part**.

**Subtitle File**:
A subtitle file next to a **Media File**'s video, whose name starts with the video's, such as `Night of the Living Dead (1968).en.srt`.

**Video Track**:
A picture stream in a **Media File**'s video, such as the film itself. Cover art isn't one.

**Default Video Track**:
The **Video Track** a **Media File** plays: the one its file marks default, else its first.

**Definition**:
How sharp a **Media File**'s video is, from the size of the pictures of its **Default Video Track**: SD, 720p, 1080p or 4K. A wide film, whose pictures are less high as they leave out the black bars, keeps the **Definition** it would have with them.

**Keyframe**:
A frame of a **Media File**'s video that shows on its own, without the frames before it: where its video can be cut. WatchClub keeps when each one shows and the bytes of video it holds up to the next, exact in an MP4 and an AVI, and an estimate in an MKV, whose index counts every track together. A file without an index or a duration is read whole, which gives them exactly.

**Audio Track**:
A sound stream in a **Media File**'s video, such as the dialogue in one language, a commentary or an audio description.

**Text Track**:
A stream of subtitles, as text or pictures, in a **Media File**'s video or in one of its **Subtitle Files**.

**Forced Text Track**:
A **Text Track** that only translates what the audio's language doesn't cover, such as signs or lines in another language.

**SDH Text Track**:
A **Text Track** that also describes sounds and names who speaks, for deaf and hard of hearing viewers.

**Track Correction**:
What the **Instance Administrator** says a track really is, when its file marks it wrongly: the language of an **Audio Track** or a **Text Track**, and whether a **Text Track** is a **Forced Text Track** or an **SDH Text Track**.

**Download**:
A **User** saves a **Media File**, a video or an ebook, to their device, as it is on the server. The Downloading of a **Content Request** is a **Source** bringing a file to the server.

**Browse**:
The WatchClub interface where a **User** looks through the **Library**, one **Content Type** at a time.

**Media Browser**:
The WatchClub interface where the **Instance Administrator** looks through every **Media File**, plays them, finds the **Unmatched** ones, matches them by hand, corrects their tracks, or removes them.

### Rules

- Every **User** sees the whole **Library** in **Browse**, one **Content Type** at a time, **Movies** first
- Not watched, a filter of **Browse**, hides what the **User** has **Watched**, and keeps what they haven't started or are in the middle of. A **Content** they finish while it's on stays until the list loads again
- Recommended by friends, a filter of **Browse**, keeps only what other **Users** recommended to the **User**, deleted **Users** included
- In **Browse**, on **Home** and among the ready ones of **My Requests**, a **Content**'s poster shows who recommended it to the **User**, except deleted **Users**
- A **Content**'s poster shows its title and its Play or Request button once the **User** points at it, or on a first tap on a touch screen, where the next tap plays, requests or opens the **Content**
- A **Content** joins the **Library** when a **Media File** first holds a **Part** of one of its **Media**. Its later **Media Files**, such as new **TV Show Episodes** or a better file, don't make it new again
- A **Media** is in the **Library** when a **Media File** holds one of its **Parts**
- A **Media** can exist without a **Media File**, such as a **TV Show Episode** that isn't out yet
- A **Media File** can hold **Parts** of several **Media**, such as a video of two **TV Show Episodes**
- Any **User** can **Download** any **Media File** in the **Library** that isn't **Unmatched**, except in the app on a TV. **Download** offers every **Media File** that holds a **Part** of the **Media**, and asks which when there are several. On a **Book**, it's in the pop-up of **Read**
- Only the **Instance Administrator** uses the **Media Browser**, which shows the **Media Files** of every **Source**, and finds them by their path or their **Content**'s title. **Play** there plays that **Media File**, unless it's **Unmatched** or an ebook
- The **Instance Administrator** can match a **Media File** by hand to one or more **Media** of one **Content** of its **Source**'s **Media Type**, such as two **TV Show Episodes**: it then holds the first **Part** of each, in place of its **Parts**
- A **Media Import** only matches new files: a **Media File** keeps its **Parts**, those matched by hand included, or stays **Unmatched**, until the **Instance Administrator** matches it by hand or removes it
- Removing a **Media File** in the **Media Browser** leaves its file on disk: the next **Media Import** of its **Source** brings it back, and matches it again
- Reading a video with ffprobe gives its **Video**, **Audio** and **Text Tracks**, and reading a **Subtitle File** its **Text Tracks**: they replace those the file had. Files often mark their tracks wrongly, so titles and names correct them, unless a title is a release's name
- Reading a video also reads the **Keyframes** of its **Default Video Track**, from the index its file keeps of them: an MKV's Cues, an MP4's sample tables or an AVI's index. Without an index or a duration, a **Media Import** reads the whole video, once every other file is saved
- An ebook isn't read: it has no tracks, duration, **Keyframes** or **Subtitle Files**
- An **Audio Track**'s language is its file's, else the one its title names, else a code in its title. Its region is its file's, else one a code in its title gives, such as pt-BR, else one a word gives, such as VFQ or Latin American. Words such as Commentary say it's a commentary or an audio description
- A **Text Track** gets its language and region as an **Audio Track** does, from its **Subtitle File**'s name when it's in one, such as `fr` in `The Kid (1921).fr.srt`. It's an **SDH Text Track** when its file flags it, or its title or name says SDH, CC or HI, unless HI is its language, Hindi
- A **Text Track** in a video is forced when its title says Forced or Signs, and full when it says Full or Complet. Otherwise, one its file flags forced is forced when it has fewer than 5 lines per minute of the video, a count mkvmerge writes in the file, and without a count, when an **Audio Track** is in its language
- A **Subtitle File** is full when its name says Full or Complet. When its name says Forced, it's forced if it has fewer than 5 lines per minute of its video, and full otherwise
- A **Track Correction** wins over all of these, for every **User**. It stays when an import reads the same file again, and goes when another file replaces it: its size or modification time changed

## Playback

### Terms

**Play**:
A **User** watches a **Media** in the **Player**.

**Player**:
The WatchClub interface where a **User** watches a **Media**, one **Media File** at a time.

**Version**:
One of the **Media Files** that **Play** can start a **Media** with, such as one in 4K and one in 1080p.

**Quality**:
A form of a **Media File**'s video that the **Player** can play: the **Original**, or the video re-encoded in H.264 at a usual size, such as 720p. The **Player** picks one for its device and connection, and on the web the **User** can pick one.

**Original**:
A **Media File**'s own video, as its file holds it.

**Thumbnail**:
A small picture of a moment of a **Media File**'s video, which the seek bars show where the **User** points or drags. WatchClub makes one every 5 seconds, from the nearest **Keyframe**, ahead of playing.

**Marker**:
A part of a **Media File**'s video that WatchClub finds: its **Intro**, its **Recap** or its **Credits**.

**Intro**:
The opening sequence that the **TV Show Episodes** of a **TV Show** share, or a **Movie**'s.

**Recap**:
The summary of earlier **TV Show Episodes** at the start of one.

**Credits**:
The list of names at the end of a video.

**Text Track Choice**:
A **Text Track** a **User** can pick in the **Player**. The **Player** offers one per language and region among the **Track Languages** and the **Content**'s original language, never a **Forced Text Track**.

**Preferred Audio Track**:
The **Audio Track** a **Media File** starts with, from its **User**'s **User Preferences**.

**Preferred Text Track**:
The **Text Track Choice** a **Media File** starts with, from its **User**'s **User Preferences**, or none when subtitles are off.

### Rules

- Any **User** can **Play** any **Media** in the **Library**
- **Play** on a **Movie** or a **Sports Event** plays its **Media**. On a **TV Show**, it plays the **TV Show Episode** the **User** watches next. When that one isn't in the **Library**, **Play** names it and stays disabled, rather than skip to a later one. **Play** shows as **Resume** when the **Media** has a position to resume from. Each **TV Show Episode** in the **Library** plays from the **TV Show**'s Episodes
- The **Versions** of a **Media** are the **Media Files** that start with the **Part** the **User** resumes in, else with its first **Part** in the **Library**. When there are several, **Play** asks which one. It suggests the last **Media File** the **User** played of the **Content**, else the closest to it, else the best one. Every **User** sees their file names, without their folders
- When a **Media File** ends, the **Player** plays the one that holds the next **Part**, unless the **User** canceled it. After the last **Part**, it plays the next **TV Show Episode** that the **Media File** doesn't hold, leaving out those neither released nor in the **Library**. After the last, or when that **TV Show Episode** isn't in the **Library**, it closes: it never skips a missing one. The **Player** always starts at the beginning of the **Media File** it moves to, even when the **User** stopped in the middle of it
- On the web and on phones, the **Player** first counts down 5 seconds of video, from the start of the **Credits**, or 5 seconds before the end. The **User** can play the next **Media File** at once, or cancel: the **Player** then stays on this one, even once it ends
- Of several **Media Files** that can play next, the **Player** plays the closest to the one before it: the closest **Definition**, the higher of two as close, then HDR or not alike, then the same **Source**, then the closest bit rate, then the oldest. One that repeats none of the **Parts** just played comes first
- On the web and on phones, the **Player**'s previous and next buttons go to the **Media Files** before and after the one playing. Next goes to the one that its end plays, and stays disabled when that **TV Show Episode** isn't in the **Library**. Previous goes to the one that holds the **Part** before, else to the first **Part** in the **Library** of the previous **TV Show Episode**, and skips those that aren't in the **Library**
- The **Original** plays on the devices that decode it, when it's H.264, HEVC or AV1. The other **Qualities** are in H.264, each named after the usual size its pictures fit in, whatever their shape: 1920 × 1080 for 1080p, 1280 × 720 for 720p and 854 × 480 for 480p. There's one for each **Definition** below the **Original**'s, unless it isn't lighter than the **Qualities** above it, and one in the **Original**'s **Definition**, up to 1080p, when no device plays it as it is or it isn't H.264. A **Quality** is made only while someone plays it
- On the web, the **Player** offers Auto and one **Quality** per **Definition**, the best first, using the **Original** when the browser decodes it and hiding the menu when only one **Quality** exists. The **Original** and Auto show with the **Definition** that plays, such as Original (1080p)
- Audio plays in stereo, from any **Audio Track**
- An **Audio Track** or a **Text Track** is named after its language, then its region, in the **User**'s language, such as French (Canada). An **Audio Track**'s title follows, as in French (Canada, VFQ), unless it only repeats them, and without the language's name at its start, or its code before a codec, as in FR AC3. The name says when it's a commentary or an audio description. The others in the **Content**'s original language are marked Original
- A **Media File** starts with its **Preferred Audio Track** and **Preferred Text Track**. The **User** can switch to any **Audio Track** or **Text Track Choice**, or turn subtitles off
- While subtitles are off, the **Forced Text Track** in the language of the audio shows, if the **Media File** has one that isn't picture-based, in a language the **Player** offers, and changes with the audio. Of several regions, it's the one of the **Audio Track**, else the one that suits the **User**'s **Locale**. The **Player** and the **Remote** only say that subtitles are off, and a **Problem Report** names it
- The next **Media File** of the same **Content** that a **Screen** moves to keeps the language of the audio and the subtitles, or subtitles off, with its own **Forced Text Track**. Another **Content**, and a **Media File** without that language, start with the **Preferred Audio Track** and the **Preferred Text Track**. None of it changes the **User Preferences**, and it ends when the **Player** closes
- The **Preferred Audio Track** is in the **Preferred Audio Language**, else in the **Content**'s original language, else the file's default **Audio Track**. It's never a commentary or an audio description unless the file has nothing else. An **Audio Track** without a language counts as in the **Content**'s original language, unless another one of the file is in it, other than a commentary or an audio description: its language is then unknown
- Bokmål and Nynorsk count as Norwegian, and keep their own names. A **Media File** with both plays the one that matches exactly
- A **Media File** has at most one **Intro**, one **Recap** and one **Credits**. They come from its named chapters, else, for an **Intro** or **Credits**, from the audio that the **TV Show Episodes** of a season share. A **Sports Event** has none
- An **Intro** and a **Recap** end in the first half of the video. **Credits** start in its second half, and end in its last minute. When in doubt, WatchClub gives none
- On the web and on phones, the **Player** offers to skip the **Intro** or the **Recap** while it plays
- A **Text Track Choice** is a regular **Text Track** when its language and region have one, else an **SDH Text Track**, and the other way around for a **User** with **Prefer SDH**. A picture-based **Text Track**, and one whose language its file leaves out, are never choices
- The **Preferred Text Track** is the **Text Track Choice** in the **Preferred Subtitle Language**, unless the audio is in one of the **Languages Without Subtitles**. Otherwise, there's none, and subtitles are off
- Of several **Text Track Choices** in that language, such as French and French (Canada), the **Preferred Text Track** is the one in the region of the **User**'s **Locale**, else the one without a region, else the first

## Playback Sessions

### Terms

**Playback Session**:
What a **User** is watching now, and the **Screen** it plays on. It belongs to the **User**, not to a device.

**Screen**:
An app that plays a **User**'s videos: a **Player**, in a browser or on a phone, or a **TV**. It drives itself, and says what it shows.

**TV**:
A **Screen** on a television: one with Google Cast, such as a Chromecast, or the app on a TV.

**Cast**:
A **User** moves their **Playback Session** from the **Player** to a **TV** with Google Cast, which goes on from the same position.

**Remote**:
The WatchClub interface where a **User** controls what their connected **Screen** plays, from any of their other devices.

**Up next**:
The **Media Files** that play after the one on the **Screen** that the **Remote** controls, which it lists.

**Watch here**:
A **User** moves what their **Screen** plays to the device they hold, which becomes the **Screen**.

**Stop**:
A **User** ends the **Playback Session** from the **Remote**, which closes the **Player** or the **TV**.

**Watching Now**:
A **User** whose **Screen** is connected and isn't paused, with what it plays.

### Rules

- A **User** has at most one **Playback Session**, which plays on one **Screen** at a time. Others only see that they're **Watching Now**, and what
- **Play** plays on the **Screen** that's already connected, playing or paused, and changes nothing when it already plays that **Media File**. Without one, the **Player** in hand becomes the **Screen**. It stays the same **Screen** when it moves to another **Media File**, and two tabs of a browser are two **Screens**
- A **Screen** that lost the **Playback Session** stops, and a **Player** tells the **User** that they're watching somewhere else. It never takes the **Playback Session** back by itself: the **User** has to **Play** again
- Only the **Screen** that has the **Playback Session** saves the **User**'s **Watch Progress**, and one that they just **Stopped** saves where it was
- A **Screen** that isn't connected, such as on a locked phone, shows nowhere, and **Play** on another device takes the **Playback Session**. It comes back by itself, unless another **Screen** has the **Playback Session** or the **User** **Stopped** it
- **Watch here** goes on at the same position, with the same audio and subtitles
- A **User** can **Cast** from the **Player** in Chrome, and in the mobile app on a phone. Until the **TV** takes over, within 30 seconds, the **Player** stays the **Screen**
- A **Cast** keeps the position of the **Player**, its audio, its subtitles and its **Quality**
- A **TV** with Google Cast plays on its own: the device that cast can close WatchClub. Signing out on that device stops the **TV**
- When a **Media File** ends, that **TV** plays the first one of **Up next** from its beginning, as the **Player** would, up to the first **TV Show Episode** missing from the **Library**. When there's none, it closes. An item the **User** picks in **Up next** starts at its beginning too, on every **Screen**
- On that **TV**, the **Quality** stays for the next **Media Files**, and one without it plays in Auto
- The **Remote** offers the **Audio Tracks**, the **Text Track Choices** and the **Qualities** that its **Screen** can play. The mobile app offers no **Quality**, on a phone or on a **TV**, and a **TV** with Google Cast leaves out an **Original** that it may not play

## Watch Progress

### Terms

**Watch Progress**:
What a **User** watched of a **Media**: whether it's **Watched**, the position they stopped at, and the **Media File** they last played. Each **User** has their own. Others only see them as a **Watcher**, **Watching Now** or in the **Activity Feed**.

**Resume**:
A **User** plays a **Media** from the position they stopped at.

**Watched**:
A **Media** that its **User** finished, or a **TV Show** whose released **TV Show Episodes** all are. A **Book** is read rather than watched.

**Mark as Watched**:
A **User** makes a **Content**, a season or a **TV Show Episode** **Watched** without playing it, which clears its position.

**Mark as Not Watched**:
A **User** clears their **Watch Progress** of a **Content**, a season or a **TV Show Episode**.

**Continue Watching**:
The **Content** a **User** is in the middle of, the last watched first.

**Hide from Continue Watching**:
A **User** takes a **Content** out of their **Continue Watching** until they **Play** it again. It keeps its **Watch Progress**.

**Watcher**:
A **User** who watched a **Content**, or is watching it: they **Watched** one of its **Media**, or are at least 10% into one.

### Rules

- **Mark as Watched** and **Mark as Not Watched** work on any **Content**, in the **Library** or not
- **Mark as Watched** leaves out the **TV Show Episodes** that aren't released: those without a release date, or with one after today, in UTC. **Mark as Not Watched** clears every one
- A **TV Show** is **Watched** once all its released **TV Show Episodes** are, one at least, so a new one makes it in progress again. It's in progress once one **TV Show Episode** is **Watched** or started
- Playing 90% of a **Media**, counted through all its **Media Files**, or reaching the **Credits** of the last one, makes it **Watched** and clears its position, so it then plays from the beginning. Playing it again keeps it **Watched**, and saves a new position
- The **Player** saves the position every 10 seconds of video, so also after a jump of as much, as the **Credits** start, and when the **User** pauses, leaves the **Player** or hides the app. A **Media File** of several **TV Show Episodes** saves the position of each
- **Resume** starts where the **User** stopped, in the **Media File** they last played or in another **Version**, such as a better one that replaced it
- In a **TV Show**, the **User** watches next the **TV Show Episode** they last played or marked while it has a position, else the next one after it, **Watched** or not, else the first one that isn't **Watched**, both leaving out those neither released nor in the **Library**. Of several at the same time, such as a season they marked, the last in watching order counts. Once they're all **Watched**, or before the **User** starts any, it's the first one
- What a **User** watches next depends on their **Watch Progress**, not on what the **Library** has: a missing **TV Show Episode** is never skipped, and marking it as **Watched** moves on to the next
- **Continue Watching** has the **Movies** and **Sports Events** that the **User** is at least 10% into, and the **TV Shows** in progress with a **TV Show Episode** **Watched** or at least 10% played. A **TV Show** they finished comes back while they're at least 10% into one of its **TV Show Episodes** again. It shows each **TV Show** once, with the **TV Show Episode** they watch next
- A **Content** leaves **Continue Watching** 90 days after its **User** last played or marked it. It stays when what they watch next isn't in the **Library**, with **Play** disabled
- **Hide from Continue Watching** lasts until the **Player** next saves a position in that **Content**. **Mark as Watched** and **Mark as Not Watched** don't bring it back
- Every **User** sees the **Watchers** of every **Content** on its page, themselves included: whether each finished it, and when they last played or marked it, the last first

## Activity Feed

### Terms

**Activity Feed**:
What the **Users** finished playing lately, the latest first, which every **User** sees.

**Feed Event**:
One **Media** that a **User** finished playing.

**Feed Entry**:
The **Feed Events** of one **User** that go together, such as an evening of **TV Show Episodes**, which the **Activity Feed** shows as one line.

### Rules

- Playing a **Media** until it's **Watched** adds a **Feed Event**, also when the **User** plays it again. **Mark as Watched** adds none, and **Mark as Not Watched** removes none
- A **Feed Event** joins the **User**'s latest **Feed Entry** when that one started less than 12 hours ago, whatever they watched in between. Otherwise, it starts a new one
- A **Feed Entry** holds a **Media** once, and sits at the time of its latest **Feed Event**
- Deleting a **User** deletes their **Feed Entries**

## Playlists

### Terms

**Playlist**:
A named collection of **Content** owned by one **User**, private until they share it with other **Users**.

**Playlist Item**:
One **Content** in a **Playlist**, with who added it and when.

**Add to Playlist**:
Put a **Content** in one or more **Playlists**.

**Remove from Playlist**:
Take a **Content** out of a **Playlist**, without deleting the **Content**.

**Share Playlist**:
The owner of a **Playlist** gives one or more **Users** **Playlist Access** to it.

**Playlist Access**:
What a **User** can do with a **Playlist** shared with them: View it, or Edit it to also add and remove **Content**.

**Shared Unseen**:
A **Playlist** shared with a **User** since they last left their Playlists.

### Rules

- A **Playlist** is owned by exactly one **User**, who can own any number of them
- A **Playlist** other than To Watch has a name of up to 30 characters, chosen by its owner. A **Playlist** shows the poster of its last added **Content**
- A new **User** starts with one **Playlist**, To Watch, named in their language. They can share or delete it like any other, but not rename it; once deleted, it doesn't come back
- A **Playlist** is private: only its owner sees it until they **Share Playlist**
- **Share Playlist** gives each chosen **User** View or Edit **Playlist Access**, and takes it from the others
- A **User** with View access sees the **Playlist**; with Edit access, they can also **Add to Playlist** and **Remove from Playlist**, whoever added the **Content**
- Only the owner can **Share Playlist**, rename the **Playlist** or delete it
- Everyone with **Playlist Access** sees who else has it, and who added each **Content**
- A **Playlist** shows its **Playlist Items** the last added first, each with Play, Request, or the **Content Request Status** of the **Content Request** the **User** follows
- A **Playlist** holds a **Content** at most once: adding it again changes nothing
- A **Playlist** holds whole **Content** of any **Content Type**, in the **Library** or not: a whole **TV Show**, never a **TV Show Episode**
- **Add to Playlist** saves the **Content** from its **Metadata Provider** first when nobody opened it yet
- **Share Playlist** makes the **Playlist** **Shared Unseen** for each **User** it gives **Playlist Access** to, until they leave their Playlists; the link to Playlists counts them. Changing a **User**'s **Playlist Access** doesn't make it **Shared Unseen** again
- Deleting a **User** deletes the **Playlists** they own, for the **Users** they were shared with too, and keeps the **Playlist Items** they added to others, shown as added by a deleted **User**

## Sources

### Terms

**Source**:
Where WatchClub imports **Media Files** from: a folder on the server, or an **Automation App**, which also downloads the **Content** WatchClub asks it for.

**Automation App**:
An app that downloads and organizes one kind of **Content**, often called an \*arr app: Radarr for **Movies**, Sonarr for **TV Shows**, Sportarr for **Sports Events** and Chaptarr for **Books**.

**Source Type**:
The kind of **Source**: Filesystem, Radarr, Sonarr, Sportarr or Chaptarr.

**Source Configuration**:
What the **Instance Administrator** sets up for a **Source**: its folder on the server, or its **Automation App**'s address, API key, download quality and download folder, and Chaptarr's metadata profile.

**Media Import**:
One run that brings a **Source**'s files into WatchClub: it lists them, saves the new and changed ones as **Media Files** matched to their **Content**, with their tracks and **Subtitle Files**, and removes those gone.

### Rules

- Only the **Instance Administrator** manages **Sources**
- A **Source** has exactly one **Source Type** and one **Media Type**, which never change. A Filesystem **Source**'s **Media Type** is the one it was created with; Radarr brings **Movies**, Sonarr **TV Show Episodes**, Sportarr **Sports Events** and Chaptarr **Ebooks**
- An **Automation App**'s **Source** needs it at a version WatchClub works with: Radarr 5.3, Sonarr 4.0.10, Sportarr 4.1.12, Chaptarr 0.9.1000, or later. Setting one up with an older app fails
- A **Source** of videos brings in its MKV, MP4 and AVI files, and leaves out the videos in other formats, whatever its **Source Type**
- A Filesystem **Source** of **Ebooks** brings in its EPUB, MOBI, AZW, AZW3 and PDF files. Unlike videos, it doesn't skip the files whose names end like a sample or an extra
- A Chaptarr **Source** brings in the ebook files of the **Books** whose author is on its quality profile and in its root folder, with the extensions a Filesystem **Source** of **Ebooks** brings in. It leaves out Chaptarr's audiobooks
- A file of the **Content** that a **Source Request** asked an **Automation App**'s **Source** for holds that **Content**: a **Media Import** finds it by that **Content**'s ID before any other step, whatever ID the app gives it
- Deleting a **Source** removes its **Media Files** from WatchClub, but leaves them on disk
- The **Instance Administrator** runs a **Media Import** for a **Source**, of its new and changed files or of all its files. Every 15 minutes, WatchClub runs one for every **Source**, of its new and changed files
- A **Source** has one **Media Import** at a time: a new one can't start while another waits or runs
- A file changed when its size, modification time or change time did. A new video is read and matched; a changed one is read again and keeps its **Parts**, as its path didn't change. Importing all its files reads every video and **Subtitle File** again. A new or changed **Subtitle File** is read without reading its video again. An ebook isn't read: a new one is matched, and a changed one keeps its **Parts**
- A video that ffprobe can't read, or that has no video stream, fails like a video whose matching fails. So does one that must be read whole, when its file changed less than 5 minutes ago or when reading it fails, which WatchClub tries again after 24 hours, or once the file changes
- A **Subtitle File** that ffprobe can't read, or that has no subtitle stream, isn't saved, and the next import tries it again
- A **Media Import** finds a new video's **Movie** at TMDB by its TMDB ID, else its IMDb ID, else its title and year, and saves the **Movie** again when it was saved over 15 minutes ago. The **Media File** then holds the **Movie**'s first **Part**
- A **Media Import** finds a new video's **TV Show** at TMDB by its TMDB ID, else its TVDB ID, else its IMDb ID, else its title and year, and saves the **TV Show** again when it was saved over 15 minutes ago. The **Media File** then holds a **Part** of each **TV Show Episode** the video has
- Sonarr and file names number **TV Show Episodes** like TVDB, which splits some that TMDB keeps whole, so their numbers can drift apart from TMDB's. Each episode a video has is the **TV Show Episode** with its season and number when their titles match, else the one with its title that aired within a day of it, or in its season when the video gives no air date, else the one with its number. When its title ends with a part number, such as "(2)", and the **TV Show Episode**'s doesn't, the video holds that **Part** of it; otherwise, its first
- A video is **Unmatched** when one of its episodes is none of its **TV Show**'s, such as a special, or when its name gives no season and episode
- A **Media Import** finds a new video's **Sports Event** at sportarr.net by its sportarr.net ID, else its title and year: the only **Sports Event** of that year whose title has the most of the video's first words, two at least. It saves the **Sports Event** again when it was saved over 15 minutes ago. The **Media File** then holds the **Part** whose number Sportarr or the video's name gives, such as `pt3`, else the first. A **Part** without a name gets the one Sportarr gives it, such as Main Card, and keeps it
- A **Media Import** finds a new ebook's **Book** at Hardcover by the Hardcover ID Chaptarr gives it, else by its title and author, which Chaptarr or its path gives. A path's author is its folder right under the **Source**'s folder. A path's title is its name without its extension, what's in brackets and the part that is its author, cut at ` - `, such as `Frankenstein` for `Mary Shelley/Frankenstein (12)/Frankenstein - Mary Shelley.epub`. Hardcover's search looks for them without the parts of the title that are only a number, such as a series' `01`, unless it has only those. Of the first 20 **Books** it finds, the **Media Import** takes the first whose title, or one of its editions', is the file's title or one of its parts between ` - `, and one of whose authors' last name, never an illustrator's, is in the file's author or title. It saves the **Book** again when it was saved over 15 minutes ago. The **Media File** then holds the one **Part** of its **Ebook**
- A **Media Import** leaves out the videos Sportarr parks, such as a UFC event's **Parts** once it keeps the whole event
- A **Media Import** removes the **Media Files** that its **Source** no longer lists and that are gone from disk, with their **Subtitle Files**, and none when the **Source** lists no file. Their **Parts** stay
- A **Media Import** goes on when one **Content** fails, and stops without removing any file when it can't list its **Source**'s files

## Requests

### Terms

**Content Request**:
A **User**'s request for WatchClub to bring a **Content** to the **Library**, for everybody.

**Request Content**:
A **User** makes the **Content Request** for a **Content**, which the **Sources** that can download it then download.

**Request Subscriber**:
A **User** who follows a **Content Request** in **My Requests**: the **User** who made it, and those who chose to **Get Notified**.

**Get Notified**:
A **User** becomes a **Request Subscriber** of a **Content Request** someone else made.

**Stop Getting Notified**:
A **Request Subscriber** stops being one, so the **Content Request** leaves their **My Requests**.

**Source Request**:
WatchClub's record of asking one **Source** to download the **Content** of a **Content Request**, with the last **Download State** the **Source** showed.

**Download State**:
What a **Source** shows of a **Source Request**'s download: Downloading, with how much is done, Downloaded, once it has every file it monitors for the **Content**, Needs Attention, when a download is stuck and none goes on, or Deleted, once it no longer has the **Content**. None until it shows one. A **TV Show** is Downloaded once the **Source** has every aired episode it monitors but its specials, and how much is done counts those episodes. A **Sports Event** is Downloaded once the **Source** has it whole, or every **Part** it monitors but the Post Show, and how much is done counts those **Parts**.

**Completed Content Request**:
A **Content Request** that a **Source** downloaded, whose **Content** then had **Media Files**.

**Content Request Status**:
How far a **Content Request** got: Searching, Not Found, Not Released, Downloading, Importing, Failed or Completed. Importing means that a **Source** downloaded the file, which WatchClub hasn't imported yet.

**Unseen**:
A **Content Request** that its **Request Subscriber** hasn't seen in **My Requests** since they followed it, or since it completed.

**My Requests**:
The WatchClub interface where a **User** follows the **Content Requests** they're a **Request Subscriber** of: the Completed ones, ready, and the others, on the way.

### Rules

- Only a **Content** that isn't in the **Library** can be requested, while the **Instance** has a **Source** that can download it: Radarr's for a **Movie**, Sonarr's for a **TV Show**, Sportarr's for a **Sports Event** and Chaptarr's for a **Book**. The **Instance** only lets **Users** request **Open Content**, unless its host allows all **Content**
- A **Content** has at most one **Content Request**, made by the first **User** who requests it
- Request does **Request Content** while the **Content** has no **Content Request**, and **Get Notified** once it has one
- The **User** who makes a **Content Request** becomes its first **Request Subscriber**. Any **Request Subscriber** can **Stop Getting Notified**
- Only **Request Subscribers** see a **Content Request**'s **Content Request Status**: other **Users** see its **Content** like any other **Content** that isn't in the **Library**
- Nobody can cancel or delete a **Content Request**
- **Request Content** asks every Radarr **Source** to download the **Movie** in its quality profile and root folder, or to keep the one it has, every Sonarr **Source** to download the **TV Show**, every season but the specials, and those to come, or to keep the one it has, every Sportarr **Source** to download the **Sports Event** in its quality profile, adding its league in its root folder unless Sportarr has the league, or to keep the one it has or monitors, and every Chaptarr **Source** to download the **Book**'s ebook, adding its author in its quality profile, root folder and metadata profile unless Chaptarr has the author. Each **Source** that accepts gets a **Source Request**, and those that fail are asked again for about a day. A **Source** added after that gets none for the existing **Content Requests**
- Every 30 seconds, WatchClub saves the **Download State** that each **Source** shows of its **Source Requests** that aren't Downloaded or Deleted, of incomplete **Content Requests**. A **Source** that shows nothing, such as when it briefly loses its download client, changes nothing. Once a **Source Request** is Deleted, WatchClub never asks that **Source** for the **Content** again, even if somebody adds it back there. Each check brings in the files the **Source** has of the **Content**: a **Movie**'s or a **Book**'s once Downloaded, a **TV Show**'s episodes and a **Sports Event**'s **Parts** at each check until it's Downloaded. The next **Media Import** tries again when that fails
- A **Content Request** is Completed once a **Source** shows it Downloaded and its **Content** has **Media Files**, and stays Completed. **Content** that comes in another way doesn't complete it
- A **Content Request** is **Unseen** for a **Request Subscriber** from when they follow it until they open **My Requests**, and again once it's completed, until they open it again. The link to **My Requests** counts the **Unseen** ones. Its other changes of **Content Request Status** don't make it **Unseen**
- **My Requests** offers **Play**, or **Read** for a **Book**, on the ready ones, and on those on the way once the **Media** the **User** watches next, or the **Ebook**, is in the **Library**
- A **Completed Content Request**'s **Content Request Status** is Completed. Another's comes from its **Source Request** that got furthest: Importing when it's Downloaded, Downloading, or Failed when it Needs Attention. Without one, or when each is Deleted, it's Not Released before the **Content**'s release date, else Searching for the first 5 minutes of the request, and Not Found after
- Deleting a **User** keeps their **Content Requests**, and ends their place among the **Request Subscribers**
- Deleting a **Source** deletes its **Source Requests**, but keeps the **Content Requests**, which stay in **My Requests**. Without another **Source** that can download the **Content**, nobody else can **Get Notified**

## Problem Reports

### Terms

**Problem Report**:
What a **User** reports from the **Player** or the **Remote** about the **Media File** they're playing: what's wrong, optional details, and what the **Screen** showed at that moment.

**Report a Problem**:
Send a **Problem Report** to the **Instance Administrator** from the **Player** or the **Remote**.

**Archive a Problem Report**:
The **Instance Administrator** sets a handled **Problem Report** aside, without telling its **User**.

### Rules

- Any **User** can **Report a Problem** with the **Media File** that their **Screen** plays, even once an error stopped it
- A **Problem Report** sent from the **Remote** describes what the **Screen** it controls plays
- A **Problem Report**'s details have up to 1,000 characters
- Only the **Instance Administrator** reads and **Archives Problem Reports**. An archived **Problem Report** stays archived
- A **Problem Report** shows the titles of what its **Media File** holds now, or the file's name once it's **Unmatched**
- Deleting a **Media File** or a **User** deletes their **Problem Reports**

## Kindles

### Terms

**Read**:
The main action of a **Book**, in the place of **Play**. It shows the **Media Files** of its **Ebook**, each to **Send to Kindle** or to **Download**.

**Kindle**:
An Amazon e-reader or app that a **User** connected, with a name and the email address that Amazon gave it.

**Connect Kindle**:
A **User** gives WatchClub the address of their **Kindle**, once they approved the **Sender Address** on Amazon.

**Send to Kindle**:
A **User** has WatchClub email a **Media File** of a **Book** to one of their **Kindles**, as it is on the server.

### Rules

- Any **User** can **Read** a **Book** in the **Library**, except in the app on a TV
- A **User** can have several **Kindles**, each with another address. Only they see them, and send to them
- Deleting a **User** deletes their **Kindles**
- A **Kindle**'s address ends in `@kindle.com` or `@free.kindle.com`. Its name has up to 30 characters, and is Kindle unless the **User** gives another
- A **Kindle** only takes EPUB and PDF files, of 50 MB at most. The **Mail Server** can have a lower limit
- **Send to Kindle** needs a **Mail Server**. Without one, **Read** only offers **Download**, and Settings doesn't show the **Kindles**
- Sent means that the **Mail Server** accepted the email. Amazon never tells whether the **Book** arrived, and drops it when its **User** didn't approve the **Sender Address**

## Mail Server

### Terms

**Mail Server**:
The host's own server that WatchClub sends its emails through, such as Gmail's.

**Sender Address**:
The email address that WatchClub's emails come from.

### Rules

- Only the **Instance Administrator** sees the **Mail Server**, sets it up and turns it off
- WatchClub saves the **Mail Server**'s settings only once it could sign in with them, and never shows its password again
- Turning the **Mail Server** off keeps the **Kindles**, which can receive **Books** once it's on again

## Home

### Terms

**Home**:
The WatchClub interface that opens after signing in, where a **User** sees what's up next for them, what's **For You**, what's new in the **Library**, and what everyone is up to.

**For You**:
What was addressed to one **User** lately: the **Content** other **Users** recommended to them, their **Completed Content Requests**, and the **Playlists** shared with them.

### Rules

- **Home** shows the latest of **Continue Watching** in its spotlight, and the rest in its Up next row, then **For You**, the latest **Content** to join the **Library**, who is **Watching Now**, themselves first, and the **Activity Feed**
- The latest **Content** to join the **Library** shows the last added first: **Movies** and **TV Shows** together, then **Sports Events**, then **Books**, 12 of each at most. When the **Library** is empty, **Home** says so
- **For You** has its 5 latest items, the newest first, whether or not the **User** has seen them: by when each was recommended, whatever the replies since, was completed or was shared. A **Completed Content Request** shows to its **Request Subscribers**, while its **Content** is in the **Library**
