# Data loading in the apps

The web and mobile apps read the API through [TanStack Query](https://tanstack.com/query), with the queries they share in `packages/core`. Each screen asks for what it shows, and the API tells the app when to read it again, over the Changes stream.

## One query per Content

A screen such as Browse shows many Contents, each with its own Play or Request button. Every button reads its own query, keyed by the Content's ID, so a Content that changes reloads alone, wherever it shows.

## One call for a screen's Contents

One call per Content would mean forty calls for a page of Browse. Instead, the queries that start in the same tick go into a batcher ([TanStack Pacer](https://tanstack.com/pacer)), which asks for all their Contents in one call to `GET /api/contents/availability` and hands each query its own answer. It asks about fifty Contents at most per call, under the hundred the API accepts, so a long page splits into a few calls.

## The Changes stream

Downloads move on while a User looks at a screen, and other Users request Content. Rather than ask the API again and again, each app opens `GET /api/changes` once, a stream of Server-Sent Events, and keeps it open: the web app while the User is on a signed-in page, the mobile app while it's in front of them.

The server sends a Change for what moved: a kind and an ID, never the data itself, such as "what this Content offers changed". It sends every Change to those it concerns: everyone when a download moves on, or when a Content joins or leaves the Library, and one User when they start or stop following a Content Request. A `ping` every fifteen seconds shows the stream is alive.

## From a Change to a reload

`listenToChanges`, in `packages/core/src/changes.ts`, turns each Change into the queries that show it. A Change about what a Content offers reloads that Content's button, My Requests and the number of Unseen Content Requests. Each domain names its own queries, so a new kind of Change only touches its domain.

Reloading marks those queries as old: TanStack Query asks the API again for the ones on screen, and leaves the rest until a screen needs them.

A stream that breaks makes the app miss the Changes sent meanwhile. The app opens it again by itself, after a failure or a silence, and waits longer after each failure in a row. Each time it opens, it marks every query as old, so the screen shows what happened while it was away.
