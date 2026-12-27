# Data loading in the apps

The web and mobile apps read the API through [TanStack Query](https://tanstack.com/query), with the queries they share in `packages/core`. Each screen asks for what it shows, and the API tells the app when to read it again, over the changes stream.

## One query per Content

A screen such as Browse shows many Contents, each with its own Play or Request button. Every button and poster reads its Content's play state: whether it's in the Library, can be requested or can't, how far the User got in it, and what they watch next. Each Content has its own query, keyed by its ID, so a Content that changes reloads alone, wherever it shows.

## One call for a screen's Contents

One call per Content would mean forty calls for a page of Browse. Instead, the queries that start in the same tick go into a batcher ([TanStack Pacer](https://tanstack.com/pacer)), which asks for all their Contents in one call to `GET /api/contents/play-state` and hands each query its own answer. It asks about fifty Contents at most per call, under the hundred the API accepts, so a long page splits into a few calls.

## The changes stream

Downloads move on while a User looks at a screen, and other Users request Content. Rather than ask the API again and again, each app opens `GET /api/changes` once, a stream of Server-Sent Events, and keeps it open: the web app while the User is signed in, the mobile app while it's also in front of them. Both open it at their root, so every page hears it, the Player's included.

The server sends a change for what moved: a kind, and an ID when there can be several, never the data itself, such as "what this Content offers changed". It sends every change to those it concerns: everyone when a download moves on, when a Content joins or leaves the Library, when an Automation App Source is added or any Source is deleted, when who is Watching Now changes, or when a User finishes something, and one User when they start or stop following a Content Request, mark a Content as watched or not, hide one from Continue Watching or play it again, start, get past 10% of or finish a Media, or when their Screen shows something else, which the Remote follows. The positions that a Screen saves in between send none. A `ping`, at once then every fifteen seconds, shows the stream is alive.

## From a change to a reload

`listenToChanges`, in `packages/core/src/changes.ts`, turns each change into the queries that show it. A change about what a Content offers reloads that Content's play state, My Requests, the number of Unseen Content Requests and For You. When a Source comes or goes, one change does so for every Content. One about its Watch Progress reloads its play state, its Episodes' checks and progress bars, its Watchers, and Continue Watching. One about the User's Playback Session reloads the one answer about it, which tells the bar, the Remote and the Play buttons which Screen is connected, and what it plays. A Player doesn't need it: it hears over [its own socket](domains/playback-sessions.md) that it lost the session. Those about who is Watching Now and about the Activity Feed each reload their section of Home. Each domain names its own queries, so a new kind of change only touches its domain.

Reloading marks those queries as old: TanStack Query asks the API again for the ones on screen, and leaves the rest until a screen needs them.

A stream that breaks makes the app miss the changes sent meanwhile. The app opens it again by itself, after a failure or a silence, and waits longer after each failure in a row. Each time it opens, it marks every query as old, so the screen shows what happened while it was away.
